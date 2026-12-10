//! Loopback HTTP adapter and embedded browser assets for the shared application core.

use std::io::{self, Write};
use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use include_dir::{Dir, include_dir};
use serde_json::json;

use crate::{RegistryError, WorkspaceRegistry};

static ASSETS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/gui/dist");

/// Builds the HTTP adapter with an explicit registry; all knowledge operations use the core.
pub fn router(registry: WorkspaceRegistry) -> Router {
    Router::new()
        .route("/api/workspaces", get(list_workspaces))
        .route("/api/workspaces/initialize", post(initialize_workspace))
        .route("/api/workspaces/register", post(register_workspace))
        .route(
            "/api/workspaces/{name}/registration",
            delete(unregister_workspace),
        )
        .route("/api/workspaces/{name}/context", get(workspace_context))
        .fallback(get(asset))
        .with_state(Arc::new(registry))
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

async fn workspace_context(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path(name): Path<String>,
) -> Response {
    match registry.open(&name) {
        Ok(context) => {
            Json(json!({"ok": true, "workspace": context.path, "result": context})).into_response()
        }
        Err(error) => registry_error(error),
    }
}

fn registry_error(error: RegistryError) -> Response {
    let status = match error.code {
        "not_found" => StatusCode::NOT_FOUND,
        "invalid_input" | "invalid_workspace" => StatusCode::BAD_REQUEST,
        "already_exists" => StatusCode::CONFLICT,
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
