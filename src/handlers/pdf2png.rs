use crate::error::{ApiError, ApiResult};
use crate::extractors::image_params::{ImageParams, ImageQueryParams};
use crate::handlers::pdf2ocr::AppState;
use crate::services::PdfConversionService;
use axum::extract::{Multipart, Query, State};
use axum::Json;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;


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
    State(state): State<AppState>,
    Query(query_params): Query<ImageQueryParams>,
    mut multipart: Multipart,
) -> ApiResult<Json<PdfConversionResponse>> {
    let config = &state.config;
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
    let page_images = PdfConversionService::convert_pdf_to_images(pdf_bytes, &config, &image_params)?;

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

