use crate::core::AppCore;
use anyhow::Result;
use axum::{
    extract::{Json, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Duration};
use tokio::signal;
use tower_http::{cors::CorsLayer, timeout::TimeoutLayer, trace::TraceLayer};

/// Shared API state
#[derive(Clone)]
pub struct ApiState {
    pub core: Arc<AppCore>,
}

/// Simple query request
#[derive(Deserialize)]
pub struct QueryRequest {
    pub question: String,
}

/// Simple query response
#[derive(Serialize)]
pub struct QueryResponse {
    pub answer: String,
}

/// Custom error type for API
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("Bad request: {0}")]
    BadRequest(String),
    #[error("Internal error: {0}")]
    Internal(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match &self {
            ApiError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg.clone()),
            ApiError::Internal(msg) => (StatusCode::INTERNAL_SERVER_ERROR, msg.clone()),
        };

        let body = serde_json::json!({
            "error": {
                "message": message,
                "type": "api_error"
            }
        });

        (status, Json(body)).into_response()
    }
}

/// Health check endpoint
async fn health() -> &'static str {
    "OK"
}

/// Query endpoint
async fn query(
    State(state): State<ApiState>,
    Json(payload): Json<QueryRequest>,
) -> Result<Json<QueryResponse>, ApiError> {
    if payload.question.trim().is_empty() {
        return Err(ApiError::BadRequest("Question cannot be empty".to_string()));
    }

    if payload.question.len() > 10_000 {
        return Err(ApiError::BadRequest(
            "Question exceeds maximum length of 10,000 characters".to_string(),
        ));
    }

    let answer = state.core.query(&payload.question).await.map_err(|e| {
        tracing::error!("Query failed: {}", e);
        ApiError::Internal("Failed to process query".to_string())
    })?;

    Ok(Json(QueryResponse { answer }))
}

/// Graceful shutdown signal handler
async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c()
            .await
            .expect("Failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("Failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("Shutdown signal received");
}

/// Run the API server
pub async fn run_api_server(host: String, port: u16, core: Arc<AppCore>) -> Result<()> {
    let state = ApiState { core };

    let cors = CorsLayer::permissive();

    let app = Router::new()
        .route("/health", get(health))
        .route("/query", post(query))
        .with_state(state)
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .layer(TimeoutLayer::with_status_code(
            StatusCode::GATEWAY_TIMEOUT,
            Duration::from_secs(300),
        ));

    let addr = format!("{}:{}", host, port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("API server listening on http://{}", addr);

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_query_request_deserialize() {
        let json = r#"{"question": "What is Rust?"}"#;
        let req: QueryRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.question, "What is Rust?");
    }

    #[test]
    fn test_query_response_serialize() {
        let resp = QueryResponse {
            answer: "Rust is a systems programming language.".to_string(),
        };
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("Rust is a systems programming language."));
    }

    #[test]
    fn test_api_error_display() {
        let err = ApiError::BadRequest("missing field".to_string());
        assert_eq!(err.to_string(), "Bad request: missing field");

        let err = ApiError::Internal("something broke".to_string());
        assert_eq!(err.to_string(), "Internal error: something broke");
    }
}
