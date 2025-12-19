use crate::{config::OllamaConfig, error::{ApiError, ApiResult}};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::time::timeout;

/// Client for interacting with Ollama vision models
pub struct OllamaClient {
    base_url: String,
    http_client: Client,
    default_model: String,
    default_prompt: String,
    timeout_secs: u64,
}

/// Request payload for Ollama generate API
#[derive(Debug, Serialize)]
struct OllamaRequest {
    model: String,
    prompt: String,
    images: Vec<String>,
    stream: bool,
}

/// Response from Ollama generate API
#[derive(Debug, Deserialize)]
pub struct OllamaResponse {
    pub model: String,
    pub response: String,
    pub done: bool,
    pub total_duration: Option<u64>,
}

impl OllamaClient {
    /// Create a new OllamaClient from configuration
    ///
    /// # Arguments
    /// * `config` - OllamaConfig containing base URL, model, timeout, etc.
    ///
    /// # Returns
    /// ApiResult containing the client or an error if initialization fails
    pub fn new(config: &OllamaConfig) -> ApiResult<Self> {
        let http_client = Client::builder()
            .timeout(Duration::from_secs(config.timeout_secs + 10)) // reqwest timeout slightly higher
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(10)
            .build()
            .map_err(|e| ApiError::OllamaUnavailable(format!("Failed to create HTTP client: {}", e)))?;

        Ok(Self {
            base_url: config.base_url.clone(),
            http_client,
            default_model: config.default_model.clone(),
            default_prompt: config.default_prompt.clone(),
            timeout_secs: config.timeout_secs,
        })
    }

    /// Process a single image with Ollama vision model
    ///
    /// # Arguments
    /// * `image_base64` - Base64-encoded image (raw base64, no data URI prefix)
    /// * `model` - Vision model to use (e.g., "llama3.2-vision", "llava")
    /// * `prompt` - Text prompt describing the task
    ///
    /// # Returns
    /// ApiResult containing the Ollama response or an error
    pub async fn ocr_image(
        &self,
        image_base64: &str,
        model: &str,
        prompt: &str,
    ) -> ApiResult<OllamaResponse> {
        let request_body = OllamaRequest {
            model: model.to_string(),
            prompt: prompt.to_string(),
            images: vec![image_base64.to_string()],
            stream: false,
        };

        tracing::debug!(
            model = model,
            image_len = image_base64.len(),
            "Sending OCR request to Ollama"
        );

        let url = format!("{}/api/generate", self.base_url);
        let request = self.http_client.post(&url).json(&request_body);

        // Apply timeout at tokio level
        let response = timeout(
            Duration::from_secs(self.timeout_secs),
            request.send(),
        )
        .await
        .map_err(|_| ApiError::OllamaTimeout)??;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            tracing::error!(status = %status, body = %body, "Ollama request failed");
            return Err(ApiError::OllamaProcessingError(format!("HTTP {}: {}", status, body)));
        }

        let ollama_response: OllamaResponse = response.json().await?;
        Ok(ollama_response)
    }

    /// Process multiple images sequentially with Ollama vision model
    ///
    /// # Arguments
    /// * `images` - Vector of base64-encoded images
    /// * `model` - Vision model to use
    /// * `prompt` - Text prompt for each image
    ///
    /// # Returns
    /// ApiResult containing a vector of responses, one per image
    ///
    /// # Notes
    /// Images are processed sequentially to avoid overwhelming Ollama.
    /// Progress is logged for each page.
    pub async fn ocr_images_batch(
        &self,
        images: Vec<String>,
        model: &str,
        prompt: &str,
    ) -> ApiResult<Vec<OllamaResponse>> {
        let mut results = Vec::with_capacity(images.len());

        for (idx, image) in images.iter().enumerate() {
            tracing::info!(
                page = idx + 1,
                total = images.len(),
                "Processing page with Ollama"
            );

            let start = std::time::Instant::now();
            let response = self.ocr_image(image, model, prompt).await?;
            let duration = start.elapsed();

            tracing::info!(
                page = idx + 1,
                duration_ms = duration.as_millis(),
                "Page OCR completed"
            );

            results.push(response);
        }

        Ok(results)
    }

    /// Check if Ollama service is available
    ///
    /// # Returns
    /// ApiResult containing true if service is healthy, error otherwise
    pub async fn health_check(&self) -> ApiResult<bool> {
        let url = format!("{}/api/tags", self.base_url);
        let response = timeout(
            Duration::from_secs(5),
            self.http_client.get(&url).send(),
        )
        .await
        .map_err(|_| ApiError::OllamaUnavailable("Health check timeout".to_string()))?
        .map_err(|e| ApiError::OllamaUnavailable(format!("Health check failed: {}", e)))?;

        Ok(response.status().is_success())
    }

    /// Get the default model configured for this client
    pub fn default_model(&self) -> &str {
        &self.default_model
    }

    /// Get the default prompt configured for this client
    pub fn default_prompt(&self) -> &str {
        &self.default_prompt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ollama_client_creation() {
        let config = OllamaConfig {
            base_url: "http://localhost:11434".to_string(),
            default_model: "llama3.2-vision".to_string(),
            timeout_secs: 60,
            default_prompt: "Extract text".to_string(),
        };

        let client = OllamaClient::new(&config);
        assert!(client.is_ok());

        let client = client.unwrap();
        assert_eq!(client.default_model(), "llama3.2-vision");
        assert_eq!(client.default_prompt(), "Extract text");
    }
}
