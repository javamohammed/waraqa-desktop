use std::path::PathBuf;
use thiserror::Error;

/// Unified error type for `waraqa-ocr-core`.
#[derive(Debug, Error)]
pub enum OcrError {
    #[error(
        "failed to locate ONNX Runtime shared library ({library_name}); run scripts/fetch-native-libs or set ORT_DYLIB_PATH"
    )]
    RuntimeNotFound { library_name: String },

    #[error("ONNX Runtime error: {0}")]
    Runtime(String),

    #[error("model artifact '{name}' is missing at {}", path.display())]
    ModelMissing { name: String, path: PathBuf },

    #[error("model verification failed for '{name}': {reason}")]
    ModelVerification { name: String, reason: String },

    #[error("failed to download model '{name}': {reason}")]
    Download { name: String, reason: String },

    #[error("OCR inference error: {0}")]
    Inference(String),

    #[error("image error: {0}")]
    Image(#[from] image::ImageError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("invalid configuration: {0}")]
    InvalidConfig(String),
}

pub type Result<T> = std::result::Result<T, OcrError>;
