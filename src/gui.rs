//! Loopback HTTP adapter and embedded browser assets for the shared application core.

mod bundles;
mod report_activity;
mod reports;
mod review;

use std::io::{self, Write};
use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use include_dir::{Dir, include_dir};
use serde_json::json;

use crate::{RegistryError, WorkspaceRegistry};

mod deletion;
mod editing;
mod lifecycle;

static ASSETS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/gui/dist");

/// Builds the HTTP adapter with an explicit registry; all knowledge operations use the core.
pub fn router(registry: WorkspaceRegistry) -> Router {
    Router::new()
        .merge(reports::routes())
        .merge(review::routes())
        .merge(report_activity::routes())
        .merge(bundles::routes())
        .merge(editing::routes())
        .route("/api/workspaces", get(list_workspaces))
        .route("/api/workspaces/initialize", post(initialize_workspace))
        .route("/api/workspaces/register", post(register_workspace))
        .route(
            "/api/workspaces/{name}/registration",
            delete(unregister_workspace),
        )
        .route("/api/workspaces/{name}/context", get(workspace_context))
        .route("/api/workspaces/{name}/experiences", get(list_experiences))
        .route(
            "/api/workspaces/{name}/experiences/{id}",
            get(experience_detail),
        )
        .route(
            "/api/workspaces/{name}/experiences/{id}/lifecycle",
            post(lifecycle::transition),
        )
        .route(
            "/api/workspaces/{name}/experiences/{id}/permanent-delete",
            post(deletion::remove),
        )
        .fallback(get(asset))
        .with_state(Arc::new(registry))
}

async fn list_experiences(
    SelectedWorkspace(context): SelectedWorkspace,
    query: Result<Query<crate::ManagementQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let query = match query {
        Ok(Query(query)) => query,
        Err(error) => {
            return knowledge_error(
                &context.path,
                io::Error::new(io::ErrorKind::InvalidInput, error.body_text()),
            );
        }
    };
    match crate::Workspace::open(&context.path)
        .and_then(|workspace| workspace.list_experiences(query))
    {
        Ok(page) => {
            Json(json!({"ok": true, "workspace": context.path, "result": page})).into_response()
        }
        Err(error) => knowledge_error(&context.path, error),
    }
}

async fn experience_detail(
    SelectedWorkspace(context): SelectedWorkspace,
    Path((_name, id)): Path<(String, String)>,
) -> Response {
    let result = crate::ExperienceId::parse_str(&id)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid Experience identity"))
        .and_then(|id| crate::Workspace::open(&context.path)?.read_current(id))
        .and_then(|record| {
            record.ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "unknown Experience identity")
            })
        });
    match result {
        Ok(record) => {
            Json(json!({"ok": true, "workspace": context.path, "result": record})).into_response()
        }
        Err(error) => knowledge_error(&context.path, error),
    }
}

fn knowledge_error(workspace: &std::path::Path, error: io::Error) -> Response {
    let (status, code) = match error.kind() {
        io::ErrorKind::NotFound => (StatusCode::NOT_FOUND, "not_found"),
        io::ErrorKind::InvalidInput => (StatusCode::BAD_REQUEST, "invalid_input"),
        io::ErrorKind::WouldBlock => (StatusCode::CONFLICT, "stale_state"),
        io::ErrorKind::AlreadyExists => (StatusCode::CONFLICT, "already_exists"),
        _ => (StatusCode::INTERNAL_SERVER_ERROR, "storage_error"),
    };
    (status, Json(json!({"ok": false, "workspace": workspace, "error": {"code": code, "message": error.to_string()}}))).into_response()
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RegistrationInput {
    name: String,
    path: std::path::PathBuf,
}

async fn initialize_workspace(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Json(input): Json<RegistrationInput>,
) -> Response {
    workspace_result(registry.initialize_for_gui(&input.name, &input.path))
}

async fn register_workspace(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Json(input): Json<RegistrationInput>,
) -> Response {
    workspace_result(registry.register_for_gui(&input.name, &input.path))
}

async fn unregister_workspace(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path(name): Path<String>,
) -> Response {
    workspace_result(registry.unregister_for_gui(&name))
}

fn workspace_result(result: Result<crate::WorkspaceContext, RegistryError>) -> Response {
    match result {
        Ok(context) => {
            Json(json!({"ok":true, "workspace":context.path, "result":context})).into_response()
        }
        Err(error) => registry_error(error),
    }
}

async fn list_workspaces(State(registry): State<Arc<WorkspaceRegistry>>) -> Response {
    match registry.list() {
        Ok(listing) => {
            Json(json!({"ok": true, "workspace": null, "result": listing})).into_response()
        }
        Err(error) => registry_error(error),
    }
}

async fn workspace_context(SelectedWorkspace(context): SelectedWorkspace) -> Response {
    workspace_result(Ok(context))
}

/// Resolves a request's registration once and rejects a changed window selection before core access.
struct SelectedWorkspace(crate::WorkspaceContext);

impl axum::extract::FromRequestParts<Arc<WorkspaceRegistry>> for SelectedWorkspace {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        registry: &Arc<WorkspaceRegistry>,
    ) -> Result<Self, Self::Rejection> {
        let Path(parameters) =
            Path::<std::collections::HashMap<String, String>>::from_request_parts(parts, registry)
                .await
                .map_err(IntoResponse::into_response)?;
        // JSON escapes keep Windows and Unicode paths valid in the ASCII HTTP header boundary.
        let expected = parts
            .headers
            .get("x-daedamnesis-workspace")
            .map(|value| {
                value
                    .to_str()
                    .ok()
                    .and_then(|value| serde_json::from_str::<std::path::PathBuf>(value).ok())
                    .ok_or_else(|| {
                        registry_error(RegistryError {
                            code: "invalid_input",
                            exit: 2,
                            message: "Invalid selected workspace path.".into(),
                        })
                    })
            })
            .transpose()?;
        let context = registry
            .open_bound(&parameters["name"], expected.as_deref())
            .map_err(registry_error)?;
        // Handlers use this captured path, even if another window changes the alias afterward.
        Ok(Self(context))
    }
}

fn registry_error(error: RegistryError) -> Response {
    let status = match error.code {
        "not_found" => StatusCode::NOT_FOUND,
        "invalid_input" | "invalid_workspace" => StatusCode::BAD_REQUEST,
        "already_exists" | "workspace_changed" => StatusCode::CONFLICT,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (status, Json(json!({"ok": false, "workspace": null, "error": {"code": error.code, "message": error.message}}))).into_response()
}

async fn asset(uri: axum::http::Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() || path == "workspace" {
        "index.html"
    } else {
        path
    };
    let Some(file) = ASSETS.get_file(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let content_type = match std::path::Path::new(path)
        .extension()
        .and_then(|x| x.to_str())
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        _ => "application/octet-stream",
    };
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-cache"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        file.contents(),
    )
        .into_response()
}

/// Starts a loopback host, reports its URL, and optionally opens the system browser.
/// The host runs until interrupted; command-line operations need no running host.
pub fn run(port: u16, open_browser: bool) -> io::Result<()> {
    let registry = WorkspaceRegistry::for_user().map_err(io::Error::other)?;
    tokio::runtime::Runtime::new()?.block_on(async move {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await?;
        let address = listener.local_addr()?;
        let url = format!("http://{address}/");
        println!("{}", json!({"ok": true, "workspace": null, "result": {"url": url}}));
        io::stdout().flush()?;
        if open_browser && let Err(error) = webbrowser::open(&url) {
            eprintln!("Could not open the browser: {error}. Open {url} manually.");
        }
        let authority = address.to_string();
        let app = router(registry).layer(axum::middleware::from_fn(move |request: axum::extract::Request, next: axum::middleware::Next| {
            let authority = authority.clone();
            async move {
                // Binding loopback alone does not prevent DNS rebinding into a local service.
                let local_host = request.headers().get(header::HOST).and_then(|x| x.to_str().ok()) == Some(authority.as_str());
                let local_origin = request.headers().get(header::ORIGIN).is_none_or(|x| x.to_str().ok() == Some(format!("http://{authority}").as_str()));
                if !local_host || !local_origin { return StatusCode::FORBIDDEN.into_response(); }
                let mut response = next.run(request).await;
                response.headers_mut().insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
                response.headers_mut().insert(header::CONTENT_SECURITY_POLICY, "default-src 'self'; script-src 'self'; style-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'".parse().unwrap());
                response
            }
        }));
        axum::serve(listener, app).with_graceful_shutdown(async { let _ = tokio::signal::ctrl_c().await; }).await
    })
}
