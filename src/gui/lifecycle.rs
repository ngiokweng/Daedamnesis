//! Explicit, reasoned lifecycle maintenance through the shared Workspace mutation.

use super::*;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LifecycleInput {
    request_id: String,
    expected_state: crate::ExperienceStateToken,
    target: crate::LifecycleState,
    reason: String,
}

/// Applies the named workspace's reasoned decision and returns its persisted result or core error.
pub(super) async fn transition(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path((name, id)): Path<(String, String)>,
    input: Result<Json<LifecycleInput>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let context = match registry.open(&name) {
        Ok(context) => context,
        Err(error) => return registry_error(error),
    };
    let result = (|| {
        let Json(input) = input
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.body_text()))?;
        let id = crate::ExperienceId::parse_str(&id).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "invalid Experience identity")
        })?;
        crate::Workspace::open(&context.path)?.transition_lifecycle_identified(
            &input.request_id,
            id,
            input.expected_state,
            input.target,
            crate::RevisionContext {
                reason: input.reason,
                summary: format!("Lifecycle changed to {:?}", input.target),
                triggering_feedback: None,
            },
        )
    })();
    match result {
        Ok(outcome) => {
            Json(json!({"ok": true, "workspace": context.path, "result": outcome})).into_response()
        }
        Err(error) => knowledge_error(&context.path, error),
    }
}
