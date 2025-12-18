use crate::error::{ApiError, ApiResult};
use axum::{
    async_trait,
    extract::FromRequestParts,
    http::{header, request::Parts},
};

/// Newtype wrapper for API keys to prevent accidental exposure
///
/// This provides type safety and prevents accidentally logging or
/// exposing the API key in debug output
#[derive(Clone)]
pub struct ApiKey(String);

impl ApiKey {
    /// Create a new ApiKey
    pub fn new(key: String) -> Self {
        Self(key)
    }

    /// Get the underlying key value for comparison
    ///
    /// Only use this for constant-time comparison in the auth middleware
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// Implement Debug without exposing the actual key
impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ApiKey").field(&"[REDACTED]").finish()
    }
}

/// Extract API key from request headers
///
/// Supports two header formats:
/// - Authorization: Bearer <key>
/// - X-API-Key: <key>
#[async_trait]
impl<S> FromRequestParts<S> for ApiKey
where
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> ApiResult<Self> {
        // Try Authorization header first
        if let Some(auth_header) = parts.headers.get(header::AUTHORIZATION) {
            let auth_str = auth_header.to_str().map_err(|_| {
                ApiError::InvalidHeader("Authorization header contains invalid characters".to_string())
            })?;

            // Check for Bearer token format
            if let Some(key) = auth_str.strip_prefix("Bearer ") {
                return Ok(ApiKey::new(key.to_string()));
            } else {
                return Err(ApiError::InvalidHeader(
                    "Authorization header must use Bearer scheme".to_string(),
                ));
            }
        }

        // Try X-API-Key header as fallback
        if let Some(api_key_header) = parts.headers.get("X-API-Key") {
            let key = api_key_header.to_str().map_err(|_| {
                ApiError::InvalidHeader("X-API-Key header contains invalid characters".to_string())
            })?;
            return Ok(ApiKey::new(key.to_string()));
        }

        // No valid header found
        Err(ApiError::MissingHeader(
            "Authorization or X-API-Key".to_string(),
        ))
    }
}
