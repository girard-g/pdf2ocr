use axum::{http::StatusCode, Json};
use serde_json::{json, Value};

/// Health check endpoint (public, no authentication required)
///
/// Returns basic service status. This is useful for load balancers
/// and monitoring systems.
///
/// # Example
///
/// ```bash
/// curl http://localhost:3000/health
/// ```
pub async fn health_check() -> (StatusCode, Json<Value>) {
    (
        StatusCode::OK,
        Json(json!({
            "status": "healthy",
            "service": "pdf2png-api",
            "version": env!("CARGO_PKG_VERSION"),
        })),
    )
}

/// Protected endpoint example (requires API key authentication)
///
/// This demonstrates a route that requires authentication.
/// Access is controlled by the auth middleware.
///
/// # Example
///
/// ```bash
/// curl -H "Authorization: Bearer your-api-key" \
///      http://localhost:3000/api/v1/protected
/// ```
pub async fn protected_route() -> (StatusCode, Json<Value>) {
    (
        StatusCode::OK,
        Json(json!({
            "message": "You have successfully authenticated!",
            "data": {
                "protected": true,
            }
        })),
    )
}
