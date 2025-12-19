use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use thiserror::Error;

/// Custom error type for the API
///
/// This enum covers all error cases in our application and implements
/// IntoResponse for automatic conversion to HTTP responses.
#[derive(Error, Debug)]
pub enum ApiError {
    #[error("Authentication failed: {0}")]
    Unauthorized(String),

    #[error("Missing required header: {0}")]
    MissingHeader(String),

    #[error("Invalid header format: {0}")]
    InvalidHeader(String),

    #[error("Configuration error: {0}")]
    Configuration(String),

    #[error("Internal server error")]
    Internal(#[from] anyhow::Error),

    #[error("File too large: maximum {0}MB allowed")]
    FileTooLarge(usize),

    #[error("Invalid file type: expected PDF")]
    InvalidFileType,

    #[error("PDF processing failed: {0}")]
    PdfProcessing(String),

    #[error("Password protected PDFs are not supported")]
    PasswordProtected,

    #[error("Too many pages: maximum {0} pages allowed")]
    TooManyPages(usize),

    #[error("Missing file in upload")]
    MissingFile,

    #[error("Invalid parameter: {0}")]
    InvalidParameter(String),

    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("Ollama service unavailable: {0}")]
    OllamaUnavailable(String),

    #[error("Ollama request timeout")]
    OllamaTimeout,

    #[error("Ollama model not found: {0}")]
    OllamaModelNotFound(String),

    #[error("Ollama processing failed: {0}")]
    OllamaProcessingError(String),

    #[error("Invalid OCR parameters: {0}")]
    InvalidOcrParams(String),
}

impl ApiError {
    /// Returns the appropriate HTTP status code for each error variant
    fn status_code(&self) -> StatusCode {
        match self {
            ApiError::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            ApiError::MissingHeader(_) | ApiError::InvalidHeader(_) => {
                StatusCode::BAD_REQUEST
            }
            ApiError::Configuration(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ApiError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ApiError::FileTooLarge(_) | ApiError::TooManyPages(_) => {
                StatusCode::PAYLOAD_TOO_LARGE
            }
            ApiError::InvalidFileType | ApiError::MissingFile | ApiError::InvalidParameter(_) | ApiError::InvalidInput(_) => {
                StatusCode::BAD_REQUEST
            }
            ApiError::PasswordProtected => StatusCode::UNPROCESSABLE_ENTITY,
            ApiError::PdfProcessing(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ApiError::OllamaUnavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            ApiError::OllamaTimeout => StatusCode::GATEWAY_TIMEOUT,
            ApiError::OllamaModelNotFound(_) | ApiError::InvalidOcrParams(_) => StatusCode::BAD_REQUEST,
            ApiError::OllamaProcessingError(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Returns a client-safe error message
    ///
    /// Internal errors are sanitized to prevent information leakage
    fn client_message(&self) -> String {
        match self {
            ApiError::Unauthorized(_) => "Invalid or missing API key".to_string(),
            ApiError::MissingHeader(header) => {
                format!("Missing required header: {}", header)
            }
            ApiError::InvalidHeader(header) => {
                format!("Invalid header format: {}", header)
            }
            ApiError::FileTooLarge(max_mb) => {
                format!("File too large: maximum {}MB allowed", max_mb)
            }
            ApiError::InvalidFileType => "Invalid file type: expected PDF".to_string(),
            ApiError::PasswordProtected => {
                "Password protected PDFs are not supported".to_string()
            }
            ApiError::TooManyPages(max_pages) => {
                format!("Too many pages: maximum {} pages allowed", max_pages)
            }
            ApiError::MissingFile => "Missing file in upload".to_string(),
            ApiError::InvalidParameter(msg) => msg.clone(),
            ApiError::InvalidInput(msg) => msg.clone(),
            ApiError::OllamaUnavailable(_) => "OCR service unavailable".to_string(),
            ApiError::OllamaTimeout => "OCR request timeout".to_string(),
            ApiError::OllamaModelNotFound(model) => {
                format!("Vision model '{}' not found", model)
            }
            ApiError::InvalidOcrParams(msg) => msg.clone(),
            // Don't expose internal error details to clients
            ApiError::Configuration(_) | ApiError::Internal(_) | ApiError::PdfProcessing(_) | ApiError::OllamaProcessingError(_) => {
                "Internal server error".to_string()
            }
        }
    }
}

/// Implement IntoResponse for automatic Axum error handling
///
/// This allows returning Result<T, ApiError> from handlers
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status_code();

        // Log the full error server-side
        tracing::error!(
            error = ?self,
            status = status.as_u16(),
            "Request failed"
        );

        // Return sanitized error to client
        let body = Json(json!({
            "error": self.client_message(),
            "status": status.as_u16(),
        }));

        (status, body).into_response()
    }
}

/// Type alias for Results in this application
pub type ApiResult<T> = Result<T, ApiError>;

/// Convert multipart errors to ApiError
impl From<axum::extract::multipart::MultipartError> for ApiError {
    fn from(err: axum::extract::multipart::MultipartError) -> Self {
        ApiError::InvalidHeader(format!("Multipart error: {}", err))
    }
}

/// Convert reqwest errors to ApiError
impl From<reqwest::Error> for ApiError {
    fn from(err: reqwest::Error) -> Self {
        if err.is_timeout() {
            ApiError::OllamaTimeout
        } else if err.is_connect() {
            ApiError::OllamaUnavailable(format!("Connection failed: {}", err))
        } else if err.is_status() {
            match err.status() {
                Some(status) if status == StatusCode::NOT_FOUND => {
                    ApiError::OllamaModelNotFound("Model not found".to_string())
                }
                _ => ApiError::OllamaProcessingError(format!("HTTP error: {}", err))
            }
        } else {
            ApiError::OllamaProcessingError(format!("Request failed: {}", err))
        }
    }
}
