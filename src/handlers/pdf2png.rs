use crate::config::Config;
use crate::error::{ApiError, ApiResult};
use crate::extractors::image_params::{ImageFormat, ImageParams, ImageQueryParams};
use axum::extract::{Multipart, Query, State};
use axum::Json;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use image::{imageops::FilterType, DynamicImage, ImageFormat as ImageOutputFormat};
use pdfium_render::prelude::PdfiumError::PdfiumLibraryInternalError;
use pdfium_render::prelude::PdfiumInternalError::PasswordError;
use pdfium_render::prelude::*;
use serde::Serialize;
use std::io::Cursor;
use std::sync::Arc;

struct PageImage {
    page_number: usize,
    width: u32,
    height: u32,
    image_bytes: Vec<u8>,
    format: String,
}

#[derive(Serialize)]
pub struct PdfConversionResponse {
    pub pages: Vec<PageData>,
    pub total_pages: usize,
    pub source_filename: String,
}

#[derive(Serialize)]
pub struct PageData {
    pub page_number: usize,
    pub width: u32,
    pub height: u32,
    pub format: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<u8>,
    pub image_base64: String,
}

/// Transform PDF to PNG endpoint with multipart file upload
pub async fn transform_pdf_to_png(
    State(config): State<Arc<Config>>,
    Query(query_params): Query<ImageQueryParams>,
    mut multipart: Multipart,
) -> ApiResult<Json<PdfConversionResponse>> {
    let mut pdf_bytes = Vec::new();
    let mut filename = String::from("upload.pdf");

    // Extract PDF file from multipart
    while let Some(field) = multipart.next_field().await? {
        if field.name() == Some("file") {
            filename = field
                .file_name()
                .unwrap_or("upload.pdf")
                .to_string();

            // Validate MIME type
            if let Some(content_type) = field.content_type() {
                if content_type != "application/pdf" {
                    return Err(ApiError::InvalidFileType);
                }
            }

            // Read bytes with size limit
            let data = field.bytes().await?;
            if data.len() > config.max_file_size_mb * 1024 * 1024 {
                return Err(ApiError::FileTooLarge(config.max_file_size_mb));
            }

            pdf_bytes = data.to_vec();
            break;
        }
    }

    if pdf_bytes.is_empty() {
        return Err(ApiError::MissingFile);
    }

    // Validate PDF magic bytes
    if !pdf_bytes.starts_with(b"%PDF-") {
        return Err(ApiError::InvalidFileType);
    }

    // Merge query parameters with config defaults
    let image_params = ImageParams::from_query_and_config(
        query_params,
        &config.default_format,
        config.default_quality,
        config.default_max_dimension,
    )?;

    tracing::info!(
        "Processing with format={}, quality={}, max_dimension={}",
        image_params.format.as_str(),
        image_params.quality,
        image_params.max_dimension
    );

    // Convert PDF to images
    let page_images = handle_pdf_conversion(pdf_bytes, &config, &image_params)?;

    // Encode to base64 and build response
    let pages: Vec<PageData> = page_images
        .into_iter()
        .map(|page| PageData {
            page_number: page.page_number,
            width: page.width,
            height: page.height,
            format: page.format.clone(),
            quality: if page.format == "jpeg" {
                Some(image_params.quality)
            } else {
                None
            },
            image_base64: STANDARD.encode(&page.image_bytes),
        })
        .collect();

    Ok(Json(PdfConversionResponse {
        total_pages: pages.len(),
        source_filename: filename,
        pages,
    }))
}

/// Calculate new dimensions preserving aspect ratio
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

fn handle_pdf_conversion(
    pdf_bytes: Vec<u8>,
    config: &Config,
    image_params: &ImageParams,
) -> Result<Vec<PageImage>, ApiError> {
    let pdfium = Pdfium::new(
        Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path("."))
            .or_else(|_| Pdfium::bind_to_system_library())
            .map_err(|e| ApiError::PdfProcessing(format!("Failed to load pdfium library: {}", e)))?,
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
        let rendered = page
            .render_with_config(&render_config)
            .map_err(|e| ApiError::PdfProcessing(format!("Failed to render page {}: {}", index + 1, e)))?;

        let image = rendered.as_image();
        let rgba_image = image
            .as_rgba8()
            .ok_or_else(|| ApiError::PdfProcessing(format!("Failed to convert page {} to RGBA", index + 1)))?;

        let original_width = rgba_image.width();
        let original_height = rgba_image.height();

        // Apply downscaling if needed
        let (final_width, final_height) = calculate_downscale_dimensions(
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
                let encoder = JpegEncoder::new_with_quality(&mut image_buffer, image_params.quality);
                rgb_image
                    .write_with_encoder(encoder)
                    .map_err(|e| {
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
