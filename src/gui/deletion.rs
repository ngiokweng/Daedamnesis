//! Permanent-deletion transport; the core serializes all reference checks and effects.
use super::*;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DeleteInput {
    request_id: String,
    expected_state: crate::ExperienceStateToken,
}

pub(super) async fn remove(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path((name, id)): Path<(String, String)>,
    input: Result<Json<DeleteInput>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let context = match registry.open(&name) {
        Ok(value) => value,
        Err(error) => return registry_error(error),
    };
    let result = (|| {
        let Json(input) = input
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.body_text()))?;
        let id = crate::ExperienceId::parse_str(&id).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "invalid Experience identity")
        })?;
        crate::Workspace::open(&context.path)?.delete_experience_identified(
            &input.request_id,
            id,
            input.expected_state,
        )
    })();
    match result {
        Ok(result) => {
            Json(json!({"ok":true,"workspace":context.path,"result":result})).into_response()
        }
        Err(error) => knowledge_error(&context.path, error),
    }
}
