use axum::{Json, extract::State};

use crate::server::state::AppState;

pub async fn health(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "service": state.service_name.as_ref(),
    }))
}
