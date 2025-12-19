use crate::{
    config::Config,
    error::{ApiError, ApiResult},
    extractors::{
        image_params::ImageParams,
        ocr_params::{MultiPageStrategy, OcrParams, OcrQueryParams, OutputFormat},
    },
    services::{OllamaClient, PdfConversionService},
};
use axum::{
    extract::{Multipart, Query, State},
    Json,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;
use std::sync::Arc;

/// Application state for the OCR handler
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub ollama_client: Arc<OllamaClient>,
}

/// OCR response containing extracted text and metadata
#[derive(Serialize)]
pub struct OcrResponse {
    /// Concatenated content from all pages (empty if strategy=separate)
    pub content: String,
    /// Output format used
    pub format: String,
    /// Per-page OCR results
    pub pages: Vec<OcrPageResult>,
    /// Total number of pages processed
    pub total_pages: usize,
    /// Original PDF filename
    pub source_filename: String,
    /// Processing metadata
    pub metadata: OcrMetadata,
}

/// OCR result for a single page
#[derive(Serialize)]
pub struct OcrPageResult {
    pub page_number: usize,
    pub content: String,
    pub model_used: String,
    pub processing_time_ms: u64,
}

/// Metadata about the OCR processing
#[derive(Serialize)]
pub struct OcrMetadata {
    pub model: String,
    pub total_processing_time_ms: u64,
    pub image_format: String,
    pub image_quality: u8,
    pub max_dimension: u32,
}

/// Handler for POST /api/v1/pdf2ocr
///
/// Converts PDF to images, sends to Ollama for OCR, returns extracted text
pub async fn pdf2ocr_handler(
    State(state): State<AppState>,
    Query(query_params): Query<OcrQueryParams>,
    mut multipart: Multipart,
) -> ApiResult<Json<OcrResponse>> {
    let overall_start = std::time::Instant::now();

    // Parse and validate OCR parameters
    let ocr_params = OcrParams::from_query(query_params, &state.config)?;

    tracing::info!(
        model = ocr_params.model,
        format = ocr_params.output_format.as_str(),
        quality = ocr_params.image_quality,
        max_dimension = ocr_params.image_max_dimension,
        strategy = ocr_params.multi_page_strategy.as_str(),
        "Processing OCR request"
    );

    // Extract PDF from multipart
    let mut pdf_bytes: Option<Vec<u8>> = None;
    let mut filename = String::from("document.pdf");

    while let Some(field) = multipart.next_field().await.map_err(|e| {
        ApiError::InvalidInput(format!("Failed to read multipart field: {}", e))
    })? {
        if field.name() == Some("file") {
            filename = field.file_name().unwrap_or("document.pdf").to_string();
            let data = field.bytes().await.map_err(|e| {
                ApiError::InvalidInput(format!("Failed to read file data: {}", e))
            })?;
            pdf_bytes = Some(data.to_vec());
            break;
        }
    }

    let pdf_bytes = pdf_bytes.ok_or_else(|| {
        ApiError::InvalidInput("No file uploaded. Use multipart field 'file'".to_string())
    })?;

    // Validate PDF
    PdfConversionService::validate_pdf(&pdf_bytes, state.config.max_file_size_mb)?;

    tracing::info!(
        filename = filename,
        size_bytes = pdf_bytes.len(),
        "PDF uploaded successfully"
    );

    // Create image params for conversion (optimized for Ollama)
    let image_params = ImageParams {
        format: crate::extractors::image_params::ImageFormat::Jpeg,
        quality: ocr_params.image_quality,
        max_dimension: ocr_params.image_max_dimension,
    };

    // Convert PDF to images
    tracing::info!("Converting PDF to images");
    let page_images =
        PdfConversionService::convert_pdf_to_images(pdf_bytes, &state.config, &image_params)?;

    tracing::info!(
        page_count = page_images.len(),
        "PDF conversion completed"
    );

    // Encode images to base64
    let base64_images: Vec<String> = page_images
        .iter()
        .map(|page| STANDARD.encode(&page.image_bytes))
        .collect();

    // Send to Ollama for OCR
    tracing::info!("Sending pages to Ollama for OCR");
    let ollama_responses = state
        .ollama_client
        .ocr_images_batch(base64_images, &ocr_params.model, &ocr_params.prompt)
        .await?;

    // Build per-page results
    let mut ocr_pages = Vec::new();
    for (idx, ollama_resp) in ollama_responses.iter().enumerate() {
        let processing_time_ms = ollama_resp.total_duration.unwrap_or(0) / 1_000_000; // ns to ms

        ocr_pages.push(OcrPageResult {
            page_number: idx + 1,
            content: ollama_resp.response.clone(),
            model_used: ollama_resp.model.clone(),
            processing_time_ms,
        });
    }

    // Concatenate content if requested
    let content = match ocr_params.multi_page_strategy {
        MultiPageStrategy::Concatenate => ocr_pages
            .iter()
            .map(|p| p.content.as_str())
            .collect::<Vec<_>>()
            .join("\n\n"),
        MultiPageStrategy::Separate => String::new(), // Content is in individual pages
    };

    let total_duration_ms = overall_start.elapsed().as_millis() as u64;

    tracing::info!(
        total_pages = page_images.len(),
        total_time_ms = total_duration_ms,
        "OCR processing completed successfully"
    );

    let response = OcrResponse {
        content,
        format: ocr_params.output_format.as_str().to_string(),
        pages: ocr_pages,
        total_pages: page_images.len(),
        source_filename: filename,
        metadata: OcrMetadata {
            model: ocr_params.model,
            total_processing_time_ms: total_duration_ms,
            image_format: "jpeg".to_string(),
            image_quality: ocr_params.image_quality,
            max_dimension: ocr_params.image_max_dimension,
        },
    };

    Ok(Json(response))
}
