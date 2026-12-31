use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};

use crate::server::{error::ApiError, state::AppState};

#[derive(Deserialize)]
pub struct EchoRequest {
    pub message: String,
}

#[derive(Serialize)]
pub struct EchoResponse {
    pub service: String,
    pub message: String,
}

pub async fn echo(
    State(state): State<AppState>,
    Json(payload): Json<EchoRequest>,
) -> Result<Json<EchoResponse>, ApiError> {
    if payload.message.trim().is_empty() {
        return Err(ApiError::EmptyMessage);
    }

    Ok(Json(EchoResponse {
        service: state.service_name.to_string(),
        message: payload.message,
    }))
}
