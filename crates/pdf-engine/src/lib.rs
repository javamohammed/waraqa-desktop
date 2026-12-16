//! Cross-platform PDF loading, high-DPI rasterization (PDFium), Arabic RTL spread splitting,
//! checkpointing, and parallel multi-threaded OCR pipeline.

pub mod checkpoint;
pub mod error;
pub mod locator;
pub mod pipeline;
pub mod range;
pub mod renderer;

pub use checkpoint::CheckpointStore;
pub use error::{PdfError, Result};
pub use locator::{locate_pdfium_library, pdfium_library_filename, with_pdfium};
pub use pipeline::{PdfOcrJobConfig, PdfOcrResult, PipelineControl, PipelineProgress, run_pdf_ocr};
pub use range::PageRange;
pub use renderer::{
    PageDimensions, PdfMetadata, PdfRenderConfig, SpreadSplitMode, inspect_pdf, render_pdf_page,
    render_pdf_thumbnail, split_rtl_spread,
};

/// Returns crate metadata for health checks and UI diagnostics.
pub fn pdf_engine_info() -> &'static str {
    "waraqa-pdf-engine v0.1.0 (PDFium + parallel pipeline + checkpointing)"
}
