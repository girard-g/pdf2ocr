use crate::{
    config::Config,
    error::{ApiError, ApiResult},
    extractors::image_params::{ImageFormat, ImageParams},
};
use image::{imageops::FilterType, DynamicImage, ImageFormat as ImageOutputFormat};
use pdfium_render::prelude::PdfiumError::PdfiumLibraryInternalError;
use pdfium_render::prelude::PdfiumInternalError::PasswordError;
use pdfium_render::prelude::*;
use std::io::Cursor;

/// Represents a rendered PDF page as an image
pub struct PageImage {
    pub page_number: usize,
    pub width: u32,
    pub height: u32,
    pub image_bytes: Vec<u8>,
    pub format: String,
}

/// Service for converting PDFs to images
pub struct PdfConversionService;

impl PdfConversionService {
    /// Convert PDF bytes to a vector of images
    ///
    /// # Arguments
    /// * `pdf_bytes` - Raw PDF file bytes
    /// * `config` - Application configuration (for limits and defaults)
    /// * `image_params` - Image output parameters (format, quality, max dimension)
    ///
    /// # Returns
    /// Vector of PageImage structs, one per page
    ///
    /// # Errors
    /// Returns ApiError if:
    /// - PDF is password protected
    /// - PDF has too many pages
    /// - Rendering or encoding fails
    pub fn convert_pdf_to_images(
        pdf_bytes: Vec<u8>,
        config: &Config,
        image_params: &ImageParams,
    ) -> ApiResult<Vec<PageImage>> {
        let pdfium = Pdfium::new(
            Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path("."))
                .or_else(|_| Pdfium::bind_to_system_library())
                .map_err(|e| {
                    ApiError::PdfProcessing(format!("Failed to load pdfium library: {}", e))
                })?,
        );

        let document = match pdfium.load_pdf_from_byte_slice(&pdf_bytes, None) {
            Ok(doc) => doc,
            Err(PdfiumLibraryInternalError(PasswordError)) => {
                return Err(ApiError::PasswordProtected);
            }
            Err(e) => {
                return Err(ApiError::PdfProcessing(format!("Failed to load PDF: {}", e)));
            }
        };

        // Validate page count
        let page_count = document.pages().len() as usize;
        if page_count > config.max_pages {
            return Err(ApiError::TooManyPages(config.max_pages));
        }

        let render_config = PdfRenderConfig::new()
            .set_target_width(config.output_width)
            .set_maximum_height(config.output_height);

        let mut page_images = Vec::new();

        // Render each page to image format in memory
        for (index, page) in document.pages().iter().enumerate() {
            let rendered = page.render_with_config(&render_config).map_err(|e| {
                ApiError::PdfProcessing(format!("Failed to render page {}: {}", index + 1, e))
            })?;

            let image = rendered.as_image();
            let rgba_image = image.as_rgba8().ok_or_else(|| {
                ApiError::PdfProcessing(format!("Failed to convert page {} to RGBA", index + 1))
            })?;

            let original_width = rgba_image.width();
            let original_height = rgba_image.height();

            // Apply downscaling if needed
            let (final_width, final_height) = Self::calculate_downscale_dimensions(
                original_width,
                original_height,
                image_params.max_dimension,
            );

            let final_image = if final_width != original_width || final_height != original_height {
                tracing::debug!(
                    "Downscaling page {} from {}x{} to {}x{}",
                    index + 1,
                    original_width,
                    original_height,
                    final_width,
                    final_height
                );

                let dynamic_image = DynamicImage::ImageRgba8(rgba_image.clone());
                let resized = dynamic_image.resize_exact(
                    final_width,
                    final_height,
                    FilterType::Lanczos3, // High-quality downscaling
                );
                resized.to_rgba8()
            } else {
                rgba_image.clone()
            };

            // Encode to specified format in memory
            let mut image_buffer = Cursor::new(Vec::new());

            match image_params.format {
                ImageFormat::Png => {
                    final_image
                        .write_to(&mut image_buffer, ImageOutputFormat::Png)
                        .map_err(|e| {
                            ApiError::PdfProcessing(format!(
                                "Failed to encode page {} as PNG: {}",
                                index + 1,
                                e
                            ))
                        })?;
                }
                ImageFormat::Jpeg => {
                    use image::codecs::jpeg::JpegEncoder;
                    // Convert RGBA to RGB (JPEG doesn't support alpha channel)
                    let rgb_image = DynamicImage::ImageRgba8(final_image).to_rgb8();
                    let encoder =
                        JpegEncoder::new_with_quality(&mut image_buffer, image_params.quality);
                    rgb_image.write_with_encoder(encoder).map_err(|e| {
                        ApiError::PdfProcessing(format!(
                            "Failed to encode page {} as JPEG: {}",
                            index + 1,
                            e
                        ))
                    })?;
                }
            }

            page_images.push(PageImage {
                page_number: index + 1,
                width: final_width,
                height: final_height,
                image_bytes: image_buffer.into_inner(),
                format: image_params.format.as_str().to_string(),
            });
        }

        Ok(page_images)
    }

    /// Calculate new dimensions preserving aspect ratio
    ///
    /// # Arguments
    /// * `current_width` - Current image width
    /// * `current_height` - Current image height
    /// * `max_dimension` - Maximum allowed dimension (0 = no limit)
    ///
    /// # Returns
    /// Tuple of (new_width, new_height)
    fn calculate_downscale_dimensions(
        current_width: u32,
        current_height: u32,
        max_dimension: u32,
    ) -> (u32, u32) {
        if max_dimension == 0 {
            return (current_width, current_height);
        }

        let max_current = current_width.max(current_height);

        if max_current <= max_dimension {
            return (current_width, current_height);
        }

        let scale_factor = max_dimension as f32 / max_current as f32;
        let new_width = (current_width as f32 * scale_factor).round() as u32;
        let new_height = (current_height as f32 * scale_factor).round() as u32;

        (new_width, new_height)
    }

    /// Validate PDF file
    ///
    /// # Arguments
    /// * `pdf_bytes` - Raw PDF bytes to validate
    /// * `max_size_mb` - Maximum allowed file size in megabytes
    ///
    /// # Returns
    /// Ok(()) if valid, ApiError otherwise
    pub fn validate_pdf(pdf_bytes: &[u8], max_size_mb: usize) -> ApiResult<()> {
        // Validate size
        if pdf_bytes.len() > max_size_mb * 1024 * 1024 {
            return Err(ApiError::FileTooLarge(max_size_mb));
        }

        // Validate magic bytes
        if !pdf_bytes.starts_with(b"%PDF-") {
            return Err(ApiError::InvalidFileType);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_calculate_downscale_dimensions() {
        // No limit (max_dimension = 0)
        assert_eq!(
            PdfConversionService::calculate_downscale_dimensions(2000, 1500, 0),
            (2000, 1500)
        );

        // Already within limit
        assert_eq!(
            PdfConversionService::calculate_downscale_dimensions(800, 600, 1024),
            (800, 600)
        );

        // Width is larger, should scale down
        let (w, h) = PdfConversionService::calculate_downscale_dimensions(2000, 1500, 1024);
        assert_eq!(w, 1024);
        assert_eq!(h, 768); // 1024 * (1500/2000) = 768

        // Height is larger, should scale down
        let (w, h) = PdfConversionService::calculate_downscale_dimensions(1500, 2000, 1024);
        assert_eq!(w, 768);
        assert_eq!(h, 1024);
    }

    #[test]
    fn test_validate_pdf() {
        // Valid PDF
        let valid_pdf = b"%PDF-1.4\n...";
        assert!(PdfConversionService::validate_pdf(valid_pdf, 10).is_ok());

        // Invalid magic bytes
        let invalid_pdf = b"Not a PDF";
        assert!(matches!(
            PdfConversionService::validate_pdf(invalid_pdf, 10),
            Err(ApiError::InvalidFileType)
        ));

        // Too large
        let large_pdf = vec![b'%', b'P', b'D', b'F', b'-'];
        let large_pdf = [&large_pdf[..], &vec![0u8; 11 * 1024 * 1024][..]].concat();
        assert!(matches!(
            PdfConversionService::validate_pdf(&large_pdf, 10),
            Err(ApiError::FileTooLarge(10))
        ));
    }
}
