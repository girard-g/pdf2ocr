use crate::{
    config::Config,
    error::{ApiError, ApiResult},
    extractors::api_key::ApiKey,
};
use axum::{
    extract::{FromRequestParts, Request, State},
    middleware::Next,
    response::Response,
};
use std::sync::Arc;
use subtle::ConstantTimeEq;

/// API key authentication middleware
///
/// This middleware validates the API key using constant-time comparison
/// to prevent timing attacks. It extracts the key from request headers
/// and compares it against the configured valid key.
///
/// # Security Considerations
///
/// - Uses constant-time comparison via the `subtle` crate
/// - Never logs API keys (even on error)
/// - Fails fast with clear error messages for debugging
/// - Should be used with HTTPS in production to prevent key interception
pub async fn require_api_key(
    State(config): State<Arc<Config>>,
    request: Request,
    next: Next,
) -> ApiResult<Response> {
    // Extract parts to check headers
    let (mut parts, body) = request.into_parts();

    // Extract API key from headers using our custom extractor
    let api_key = ApiKey::from_request_parts(&mut parts, &()).await?;

    // Perform constant-time comparison to prevent timing attacks
    // This ensures that comparison time is independent of where the keys differ
    let is_valid = constant_time_compare(
        api_key.as_str().as_bytes(),
        config.api_key.as_bytes(),
    );

    if !is_valid {
        tracing::warn!("Invalid API key attempted");
        return Err(ApiError::Unauthorized("Invalid API key".to_string()));
    }

    // API key is valid, reconstruct request and continue
    let request = Request::from_parts(parts, body);
    Ok(next.run(request).await)
}

/// Perform constant-time comparison of two byte slices
///
/// This prevents timing attacks where an attacker could measure response
/// time to determine correct characters in the API key one by one.
///
/// Returns true only if both slices are equal in both length and content.
fn constant_time_compare(a: &[u8], b: &[u8]) -> bool {
    // Length check is not constant-time, but this is acceptable
    // as key length is not secret information
    if a.len() != b.len() {
        return false;
    }

    // Use subtle crate for constant-time comparison
    // This is critical for security
    a.ct_eq(b).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_constant_time_compare() {
        let key1 = b"my-secret-key-12345678901234567890";
        let key2 = b"my-secret-key-12345678901234567890";
        let key3 = b"my-secret-key-12345678901234567891";
        let key4 = b"short";

        assert!(constant_time_compare(key1, key2));
        assert!(!constant_time_compare(key1, key3));
        assert!(!constant_time_compare(key1, key4));
    }
}
