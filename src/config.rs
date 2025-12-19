use crate::error::{ApiError, ApiResult};
use std::env;

/// Application configuration loaded from environment variables
///
/// All fields are validated on construction to fail fast at startup
#[derive(Debug, Clone)]
pub struct Config {
    /// The API key used for authentication
    /// Should be at least 32 characters for security
    pub api_key: String,

    /// Address to bind the server to (e.g., "127.0.0.1" or "0.0.0.0")
    pub bind_address: String,

    /// Port to listen on
    pub port: u16,

    /// Log level (trace, debug, info, warn, error)
    pub log_level: String,

    /// Maximum PDF file size in megabytes
    pub max_file_size_mb: usize,

    /// Maximum pages to convert per PDF
    pub max_pages: usize,

    /// PNG output width in pixels
    pub output_width: i32,

    /// PNG output height in pixels
    pub output_height: i32,

    /// Default image output format (png or jpeg)
    pub default_format: String,

    /// Default JPEG quality (1-100, only applies when format is jpeg)
    pub default_quality: u8,

    /// Default maximum dimension for auto-downscaling (0 = no limit)
    pub default_max_dimension: u32,

    /// Ollama base URL
    pub ollama_base_url: String,

    /// Default Ollama vision model
    pub ollama_default_model: String,

    /// Ollama request timeout in seconds
    pub ollama_timeout_secs: u64,

    /// Default Ollama OCR prompt
    pub ollama_default_prompt: String,

    /// OCR default format (separate from pdf2png default)
    pub ocr_default_format: String,

    /// OCR default quality (separate from pdf2png default)
    pub ocr_default_quality: u8,

    /// OCR default max dimension (separate from pdf2png default)
    pub ocr_default_max_dimension: u32,
}

/// Ollama-specific configuration
#[derive(Debug, Clone)]
pub struct OllamaConfig {
    pub base_url: String,
    pub default_model: String,
    pub timeout_secs: u64,
    pub default_prompt: String,
}

impl Config {
    /// Load configuration from environment variables
    ///
    /// Returns an error if required variables are missing or invalid
    pub fn from_env() -> ApiResult<Self> {
        // Load .env file if present (fails silently if not found)
        dotenvy::dotenv().ok();

        let api_key = env::var("API_KEY").map_err(|_| {
            ApiError::Configuration("API_KEY environment variable not set".to_string())
        })?;

        // Validate API key length for security
        if api_key.len() < 32 {
            return Err(ApiError::Configuration(
                "API_KEY must be at least 32 characters".to_string(),
            ));
        }

        let bind_address = env::var("BIND_ADDRESS")
            .unwrap_or_else(|_| "127.0.0.1".to_string());

        let port = env::var("PORT")
            .unwrap_or_else(|_| "3000".to_string())
            .parse::<u16>()
            .map_err(|_| {
                ApiError::Configuration("PORT must be a valid number".to_string())
            })?;

        let log_level = env::var("LOG_LEVEL")
            .unwrap_or_else(|_| "info".to_string());

        let max_file_size_mb = env::var("MAX_FILE_SIZE_MB")
            .unwrap_or_else(|_| "10".to_string())
            .parse::<usize>()
            .unwrap_or(10);

        let max_pages = env::var("MAX_PAGES")
            .unwrap_or_else(|_| "50".to_string())
            .parse::<usize>()
            .unwrap_or(50);

        let output_width = env::var("OUTPUT_WIDTH")
            .unwrap_or_else(|_| "2000".to_string())
            .parse::<i32>()
            .unwrap_or(2000);

        let output_height = env::var("OUTPUT_HEIGHT")
            .unwrap_or_else(|_| "2000".to_string())
            .parse::<i32>()
            .unwrap_or(2000);

        let default_format = env::var("DEFAULT_FORMAT")
            .unwrap_or_else(|_| "png".to_string())
            .to_lowercase();

        // Validate format at startup
        if default_format != "png" && default_format != "jpeg" {
            return Err(ApiError::Configuration(
                "DEFAULT_FORMAT must be 'png' or 'jpeg'".to_string(),
            ));
        }

        let default_quality = env::var("DEFAULT_QUALITY")
            .unwrap_or_else(|_| "85".to_string())
            .parse::<u8>()
            .unwrap_or(85);

        // Validate quality range at startup
        if default_quality < 1 || default_quality > 100 {
            return Err(ApiError::Configuration(
                "DEFAULT_QUALITY must be between 1 and 100".to_string(),
            ));
        }

        let default_max_dimension = env::var("DEFAULT_MAX_DIMENSION")
            .unwrap_or_else(|_| "0".to_string())
            .parse::<u32>()
            .unwrap_or(0);

        // Validate max_dimension (if set, must be >= 100)
        if default_max_dimension > 0 && default_max_dimension < 100 {
            return Err(ApiError::Configuration(
                "DEFAULT_MAX_DIMENSION must be 0 (no limit) or >= 100".to_string(),
            ));
        }

        // Ollama configuration
        let ollama_base_url = env::var("OLLAMA_BASE_URL")
            .unwrap_or_else(|_| "http://host.docker.internal:11434".to_string());

        let ollama_default_model = env::var("OLLAMA_DEFAULT_MODEL")
            .unwrap_or_else(|_| "llama3.2-vision".to_string());

        let ollama_timeout_secs = env::var("OLLAMA_TIMEOUT_SECS")
            .unwrap_or_else(|_| "60".to_string())
            .parse::<u64>()
            .unwrap_or(60);

        let ollama_default_prompt = env::var("OLLAMA_DEFAULT_PROMPT")
            .unwrap_or_else(|_| "Extract all text from this document image. Preserve formatting, headings, lists, and structure. Output in markdown format.".to_string());

        let ocr_default_format = env::var("OCR_DEFAULT_FORMAT")
            .unwrap_or_else(|_| "jpeg".to_string())
            .to_lowercase();

        // Validate OCR format
        if ocr_default_format != "png" && ocr_default_format != "jpeg" {
            return Err(ApiError::Configuration(
                "OCR_DEFAULT_FORMAT must be 'png' or 'jpeg'".to_string(),
            ));
        }

        let ocr_default_quality = env::var("OCR_DEFAULT_QUALITY")
            .unwrap_or_else(|_| "85".to_string())
            .parse::<u8>()
            .unwrap_or(85);

        // Validate OCR quality
        if ocr_default_quality < 1 || ocr_default_quality > 100 {
            return Err(ApiError::Configuration(
                "OCR_DEFAULT_QUALITY must be between 1 and 100".to_string(),
            ));
        }

        let ocr_default_max_dimension = env::var("OCR_DEFAULT_MAX_DIMENSION")
            .unwrap_or_else(|_| "1024".to_string())
            .parse::<u32>()
            .unwrap_or(1024);

        Ok(Config {
            api_key,
            bind_address,
            port,
            log_level,
            max_file_size_mb,
            max_pages,
            output_width,
            output_height,
            default_format,
            default_quality,
            default_max_dimension,
            ollama_base_url,
            ollama_default_model,
            ollama_timeout_secs,
            ollama_default_prompt,
            ocr_default_format,
            ocr_default_quality,
            ocr_default_max_dimension,
        })
    }

    /// Create an OllamaConfig from this Config
    pub fn ollama_config(&self) -> OllamaConfig {
        OllamaConfig {
            base_url: self.ollama_base_url.clone(),
            default_model: self.ollama_default_model.clone(),
            timeout_secs: self.ollama_timeout_secs,
            default_prompt: self.ollama_default_prompt.clone(),
        }
    }

    /// Returns the full bind address (IP:port)
    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.bind_address, self.port)
    }
}
