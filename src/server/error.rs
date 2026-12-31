use axum::{
    Json,
    response::{IntoResponse, Response},
};
use reqwest::StatusCode;

pub enum ApiError {
    EmptyMessage,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        match self {
            Self::EmptyMessage => (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "message must not be empty" })),
            )
                .into_response(),
        }
    }
}
