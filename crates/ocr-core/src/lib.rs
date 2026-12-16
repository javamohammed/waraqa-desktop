//! Core Arabic OCR engine, Waraqa ONNX model management, full book layout & couplet analysis,
//! and unified Document AST.

pub mod analyzer;
pub mod couplets;
pub mod document;
pub mod engine;
pub mod error;
pub mod layout;
pub mod models;
pub mod runtime;
pub mod types;

pub use analyzer::{analyze_full_book_page, build_fast_structured_page};
pub use couplets::{CoupletDetector, RuleLayoutSignals, strip_arabic_diacritics};
pub use document::{
    AnnotatedLine, BlockKind, Document, LayoutBlock, LayoutRegion, PoetryCouplet, SemanticRole,
    StructuredPage,
};
pub use engine::OcrEngine;
pub use error::{OcrError, Result};
pub use layout::LayoutDetector;
pub use models::{
    ALL_ARTIFACTS, ArtifactSpec, ArtifactStatus, DownloadProgress, ModelArtifact, ModelManager,
};
pub use runtime::{
    build_cpu_session, library_filename, locate_runtime_library, shared_environment,
};
pub use types::{
    BoundingBox, ModelVariant, OcrConfig, PipelineMode, RecognizedLine, RecognizedPage,
};

/// Returns crate metadata for health checks and UI diagnostics.
pub fn engine_info() -> &'static str {
    "waraqa-ocr-core v0.1.0 (Waraqa v1 + Layout RT-DETRv2 + Couplets + Document AST)"
}
