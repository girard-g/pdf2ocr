use crate::{config::Config, error::{ApiError, ApiResult}};
use serde::Deserialize;

/// Query parameters for OCR endpoint
#[derive(Debug, Deserialize)]
pub struct OcrQueryParams {
    pub model: Option<String>,
    pub prompt: Option<String>,
    pub format: Option<String>,
    pub quality: Option<u8>,
    pub max_dimension: Option<u32>,
    pub strategy: Option<String>,
}

/// Validated OCR parameters
#[derive(Debug, Clone)]
pub struct OcrParams {
    pub model: String,
    pub prompt: String,
    pub output_format: OutputFormat,
    pub image_quality: u8,
    pub image_max_dimension: u32,
    pub multi_page_strategy: MultiPageStrategy,
}

/// Output format for OCR results
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputFormat {
    Text,
    Markdown,
    Json,
}

impl OutputFormat {
    pub fn as_str(&self) -> &str {
        match self {
            OutputFormat::Text => "text",
            OutputFormat::Markdown => "markdown",
            OutputFormat::Json => "json",
        }
    }
}

/// Strategy for handling multi-page PDFs
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MultiPageStrategy {
    /// Concatenate all pages into single content field
    Concatenate,
    /// Keep pages separate (content in pages array only)
    Separate,
}

impl MultiPageStrategy {
    pub fn as_str(&self) -> &str {
        match self {
            MultiPageStrategy::Concatenate => "concatenate",
            MultiPageStrategy::Separate => "separate",
        }
    }
}

impl OcrParams {
    /// Create OcrParams from query parameters and config defaults
    ///
    /// # Arguments
    /// * `query` - Query parameters from HTTP request
    /// * `config` - Application config for defaults
    ///
    /// # Returns
    /// Validated OcrParams or ApiError if validation fails
    pub fn from_query(query: OcrQueryParams, config: &Config) -> ApiResult<Self> {
        // Model
        let model = query
            .model
            .unwrap_or_else(|| config.ollama_default_model.clone());

        // Prompt
        let prompt = query
            .prompt
            .unwrap_or_else(|| config.ollama_default_prompt.clone());

        // Output format
        let output_format = match query.format.as_deref() {
            Some("text") => OutputFormat::Text,
            Some("markdown") | None => OutputFormat::Markdown,
            Some("json") => OutputFormat::Json,
            Some(other) => {
                return Err(ApiError::InvalidOcrParams(format!(
                    "Invalid format '{}'. Must be: text, markdown, json",
                    other
                )))
            }
        };

        // Image quality
        let image_quality = query.quality.unwrap_or(config.ocr_default_quality);
        if !(1..=100).contains(&image_quality) {
            return Err(ApiError::InvalidOcrParams(format!(
                "Quality must be 1-100, got {}",
                image_quality
            )));
        }

        // Max dimension
        let image_max_dimension = query
            .max_dimension
            .unwrap_or(config.ocr_default_max_dimension);

        // Multi-page strategy
        let multi_page_strategy = match query.strategy.as_deref() {
            Some("concatenate") | None => MultiPageStrategy::Concatenate,
            Some("separate") => MultiPageStrategy::Separate,
            Some(other) => {
                return Err(ApiError::InvalidOcrParams(format!(
                    "Invalid strategy '{}'. Must be: concatenate, separate",
                    other
                )))
            }
        };

        Ok(Self {
            model,
            prompt,
            output_format,
            image_quality,
            image_max_dimension,
            multi_page_strategy,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> Config {
        Config {
            api_key: "test-key-32-chars-long-minimum".to_string(),
            bind_address: "127.0.0.1".to_string(),
            port: 3000,
            log_level: "info".to_string(),
            max_file_size_mb: 10,
            max_pages: 50,
            output_width: 2000,
            output_height: 2000,
            default_format: "png".to_string(),
            default_quality: 85,
            default_max_dimension: 0,
            ollama_base_url: "http://localhost:11434".to_string(),
            ollama_default_model: "llama3.2-vision".to_string(),
            ollama_timeout_secs: 60,
            ollama_default_prompt: "Extract text".to_string(),
            ocr_default_format: "jpeg".to_string(),
            ocr_default_quality: 85,
            ocr_default_max_dimension: 1024,
        }
    }

    #[test]
    fn test_ocr_params_defaults() {
        let config = test_config();
        let query = OcrQueryParams {
            model: None,
            prompt: None,
            format: None,
            quality: None,
            max_dimension: None,
            strategy: None,
        };

        let params = OcrParams::from_query(query, &config).unwrap();
        assert_eq!(params.model, "llama3.2-vision");
        assert_eq!(params.prompt, "Extract text");
        assert_eq!(params.output_format, OutputFormat::Markdown);
        assert_eq!(params.image_quality, 85);
        assert_eq!(params.image_max_dimension, 1024);
        assert_eq!(params.multi_page_strategy, MultiPageStrategy::Concatenate);
    }

    #[test]
    fn test_ocr_params_custom() {
        let config = test_config();
        let query = OcrQueryParams {
            model: Some("llava".to_string()),
            prompt: Some("Custom prompt".to_string()),
            format: Some("json".to_string()),
            quality: Some(95),
            max_dimension: Some(2048),
            strategy: Some("separate".to_string()),
        };

        let params = OcrParams::from_query(query, &config).unwrap();
        assert_eq!(params.model, "llava");
        assert_eq!(params.prompt, "Custom prompt");
        assert_eq!(params.output_format, OutputFormat::Json);
        assert_eq!(params.image_quality, 95);
        assert_eq!(params.image_max_dimension, 2048);
        assert_eq!(params.multi_page_strategy, MultiPageStrategy::Separate);
    }

    #[test]
    fn test_invalid_format() {
        let config = test_config();
        let query = OcrQueryParams {
            model: None,
            prompt: None,
            format: Some("invalid".to_string()),
            quality: None,
            max_dimension: None,
            strategy: None,
        };

        let result = OcrParams::from_query(query, &config);
        assert!(matches!(result, Err(ApiError::InvalidOcrParams(_))));
    }

    #[test]
    fn test_invalid_quality() {
        let config = test_config();
        let query = OcrQueryParams {
            model: None,
            prompt: None,
            format: None,
            quality: Some(101),
            max_dimension: None,
            strategy: None,
        };

        let result = OcrParams::from_query(query, &config);
        assert!(matches!(result, Err(ApiError::InvalidOcrParams(_))));
    }

    #[test]
    fn test_invalid_strategy() {
        let config = test_config();
        let query = OcrQueryParams {
            model: None,
            prompt: None,
            format: None,
            quality: None,
            max_dimension: None,
            strategy: Some("invalid".to_string()),
        };

        let result = OcrParams::from_query(query, &config);
        assert!(matches!(result, Err(ApiError::InvalidOcrParams(_))));
    }
}
