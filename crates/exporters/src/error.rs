use thiserror::Error;

/// Unified error type for `waraqa-exporters`.
#[derive(Debug, Error)]
pub enum ExportError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("ZIP packaging error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("image encoding error: {0}")]
    Image(#[from] image::ImageError),

    #[error("PDF rendering error while building Searchable PDF: {0}")]
    Pdf(#[from] waraqa_pdf_engine::PdfError),

    #[error("invalid export configuration: {0}")]
    InvalidConfig(String),
}

pub type Result<T> = std::result::Result<T, ExportError>;
