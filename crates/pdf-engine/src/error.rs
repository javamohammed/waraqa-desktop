use std::path::PathBuf;
use thiserror::Error;

/// Unified error type for `waraqa-pdf-engine`.
#[derive(Debug, Error)]
pub enum PdfError {
    #[error(
        "failed to locate PDFium shared library ({library_name}); run scripts/fetch-native-libs or set PDFIUM_LIB_PATH"
    )]
    PdfiumNotFound { library_name: String },

    #[error("PDFium error: {0}")]
    Pdfium(String),

    #[error("PDF file not found: {}", path.display())]
    FileNotFound { path: PathBuf },

    #[error("invalid page range '{input}': {reason}")]
    InvalidPageRange { input: String, reason: String },

    #[error("page index {page} out of bounds (document has {total} pages)")]
    PageOutOfBounds { page: usize, total: usize },

    #[error("checkpoint error: {0}")]
    Checkpoint(String),

    #[error("OCR error: {0}")]
    Ocr(#[from] waraqa_ocr_core::OcrError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("pipeline cancelled by user")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, PdfError>;
