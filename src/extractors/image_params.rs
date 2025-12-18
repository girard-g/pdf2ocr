use crate::error::{ApiError, ApiResult};
use serde::Deserialize;

/// Image format options
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
}

impl ImageFormat {
    pub fn from_str(s: &str) -> Result<Self, ApiError> {
        match s.to_lowercase().as_str() {
            "png" => Ok(ImageFormat::Png),
            "jpeg" | "jpg" => Ok(ImageFormat::Jpeg),
            _ => Err(ApiError::InvalidParameter(
                "format must be 'png' or 'jpeg'".to_string(),
            )),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpeg",
        }
    }
}

/// Query parameters for image processing
#[derive(Debug, Deserialize)]
pub struct ImageQueryParams {
    pub format: Option<String>,
    pub quality: Option<u8>,
    pub max_dimension: Option<u32>,
}

/// Validated and merged image processing parameters
#[derive(Debug, Clone)]
pub struct ImageParams {
    pub format: ImageFormat,
    pub quality: u8,
    pub max_dimension: u32,
}

impl ImageParams {
    /// Create ImageParams by merging query parameters with config defaults
    pub fn from_query_and_config(
        query: ImageQueryParams,
        default_format: &str,
        default_quality: u8,
        default_max_dimension: u32,
    ) -> ApiResult<Self> {
        // Parse format
        let format = if let Some(fmt) = query.format {
            ImageFormat::from_str(&fmt)?
        } else {
            ImageFormat::from_str(default_format)?
        };

        // Validate quality
        let quality = query.quality.unwrap_or(default_quality);
        if quality < 1 || quality > 100 {
            return Err(ApiError::InvalidParameter(
                "quality must be between 1 and 100".to_string(),
            ));
        }

        // Validate max_dimension
        let max_dimension = query.max_dimension.unwrap_or(default_max_dimension);
        if max_dimension > 0 && max_dimension < 100 {
            return Err(ApiError::InvalidParameter(
                "max_dimension must be 0 (no limit) or >= 100".to_string(),
            ));
        }

        Ok(ImageParams {
            format,
            quality,
            max_dimension,
        })
    }
}
