mod config;
mod error;
mod extractors;
mod handlers;
mod middleware;

use axum::{
    extract::DefaultBodyLimit,
    middleware as axum_middleware,
    routing::{get, post},
    Router,
};
use config::Config;
use std::{net::SocketAddr, sync::Arc};
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Load configuration from environment
    let config = Config::from_env()?;

    // Initialize tracing/logging
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| format!("pdf2png_api={},tower_http={}",
                    config.log_level, config.log_level).into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    tracing::info!("Starting pdf2png-api server");
    tracing::info!("API key authentication enabled");

    // Wrap config in Arc for sharing across handlers
    let shared_config = Arc::new(config.clone());

    // Build the application with routes
    let app = create_router(shared_config);

    // Parse bind address
    let addr: SocketAddr = config
        .bind_addr()
        .parse()
        .expect("Invalid bind address");

    tracing::info!("Server listening on {}", addr);

    // Create the server with graceful shutdown
    let listener = tokio::net::TcpListener::bind(addr).await?;

    axum::serve(listener, app)
        .await?;

    Ok(())
}

/// Create the application router with all routes and middleware
fn create_router(config: Arc<Config>) -> Router {
    // Public routes (no authentication required)
    let public_routes = Router::new()
        .route("/health", get(handlers::health::health_check));

    // Protected routes (require API key authentication)
    let protected_routes = Router::new()
        .route("/api/v1/protected", get(handlers::health::protected_route))
        .route("/api/v1/pdf2png", post(handlers::pdf2png::transform_pdf_to_png))
        // Add the auth middleware to all protected routes
        .layer(axum_middleware::from_fn_with_state(
            config.clone(),
            middleware::auth::require_api_key,
        ))
        .layer(DefaultBodyLimit::max(
            (config.max_file_size_mb + 1) * 1024 * 1024  // Add 1MB for multipart overhead
        ));

    // Combine routes and add global middleware
    Router::new()
        .merge(public_routes)
        .merge(protected_routes)
        .layer(TraceLayer::new_for_http()) // HTTP request tracing
        .with_state(config)
}
