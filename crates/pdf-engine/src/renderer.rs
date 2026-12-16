//! PDF metadata extraction, high-DPI rasterization, thumbnails, and Arabic RTL spread splitting.

use std::path::{Path, PathBuf};

use image::DynamicImage;
use pdfium_render::prelude::{
    PdfDocumentMetadataTagType, PdfPage, PdfRenderConfig as PdfiumRenderConfig,
};
use serde::{Deserialize, Serialize};

use crate::error::{PdfError, Result};
use crate::locator::with_pdfium;

/// Controls how wide two-page scans (spreads) are split before OCR.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpreadSplitMode {
    /// Never split pages.
    #[default]
    Off,
    /// Automatically split pages whose aspect ratio `width / height >= 1.25`
    /// into right half first, then left half (Arabic RTL book reading order).
    Auto,
    /// Always split every page into right half then left half.
    Always,
}

/// Configuration for PDF page rasterization.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfRenderConfig {
    /// Target DPI for rendering scanned pages (clamped to 72..=600, default: 250).
    pub dpi: u16,
    /// How to handle two-page book spreads in Arabic RTL order.
    pub split_spreads: SpreadSplitMode,
    /// Optional hard cap on the longest rendered edge in pixels (protects RAM on huge posters).
    pub max_edge_px: Option<u32>,
}

impl Default for PdfRenderConfig {
    fn default() -> Self {
        Self {
            dpi: 250,
            split_spreads: SpreadSplitMode::Off,
            max_edge_px: Some(4096),
        }
    }
}

/// Dimensions of one PDF page in PostScript points (1/72 inch).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PageDimensions {
    pub page_index: usize,
    pub width_pt: f32,
    pub height_pt: f32,
}

/// Document-level metadata extracted quickly via PDFium without rasterizing pages.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfMetadata {
    pub file_path: PathBuf,
    pub file_size_bytes: u64,
    pub page_count: usize,
    pub title: Option<String>,
    pub author: Option<String>,
    pub pages: Vec<PageDimensions>,
}

/// Inspect a PDF file and return its page count, metadata, and per-page dimensions.
pub fn inspect_pdf(pdf_path: &Path, pdfium_path: Option<&Path>) -> Result<PdfMetadata> {
    if !pdf_path.is_file() {
        return Err(PdfError::FileNotFound {
            path: pdf_path.to_path_buf(),
        });
    }
    let file_size_bytes = std::fs::metadata(pdf_path)?.len();
    with_pdfium(pdfium_path, |pdfium| {
        let doc = pdfium
            .load_pdf_from_file(pdf_path, None)
            .map_err(|e| PdfError::Pdfium(e.to_string()))?;

        let metadata = doc.metadata();
        let title = metadata
            .get(PdfDocumentMetadataTagType::Title)
            .map(|t| t.value().trim().to_string())
            .filter(|s| !s.is_empty());
        let author = metadata
            .get(PdfDocumentMetadataTagType::Author)
            .map(|t| t.value().trim().to_string())
            .filter(|s| !s.is_empty());

        let page_count = doc.pages().len() as usize;
        let mut pages = Vec::with_capacity(page_count);
        for (idx, page) in doc.pages().iter().enumerate() {
            pages.push(PageDimensions {
                page_index: idx,
                width_pt: page.width().value,
                height_pt: page.height().value,
            });
        }

        Ok(PdfMetadata {
            file_path: pdf_path.to_path_buf(),
            file_size_bytes,
            page_count,
            title,
            author,
            pages,
        })
    })
}

/// Render a single PDF page (0-based `page_index`) at the requested DPI.
pub fn render_pdf_page(
    pdf_path: &Path,
    page_index: usize,
    config: &PdfRenderConfig,
    pdfium_path: Option<&Path>,
) -> Result<DynamicImage> {
    if !pdf_path.is_file() {
        return Err(PdfError::FileNotFound {
            path: pdf_path.to_path_buf(),
        });
    }
    with_pdfium(pdfium_path, |pdfium| {
        let doc = pdfium
            .load_pdf_from_file(pdf_path, None)
            .map_err(|e| PdfError::Pdfium(e.to_string()))?;
        let total = doc.pages().len() as usize;
        if page_index >= total {
            return Err(PdfError::PageOutOfBounds {
                page: page_index + 1,
                total,
            });
        }
        let page = doc
            .pages()
            .get(page_index as i32)
            .map_err(|e| PdfError::Pdfium(e.to_string()))?;
        render_loaded_page(&page, config)
    })
}

/// Render a fast preview thumbnail for a single PDF page (0-based `page_index`).
pub fn render_pdf_thumbnail(
    pdf_path: &Path,
    page_index: usize,
    max_dim_px: u32,
    pdfium_path: Option<&Path>,
) -> Result<DynamicImage> {
    if !pdf_path.is_file() {
        return Err(PdfError::FileNotFound {
            path: pdf_path.to_path_buf(),
        });
    }
    with_pdfium(pdfium_path, |pdfium| {
        let doc = pdfium
            .load_pdf_from_file(pdf_path, None)
            .map_err(|e| PdfError::Pdfium(e.to_string()))?;
        let total = doc.pages().len() as usize;
        if page_index >= total {
            return Err(PdfError::PageOutOfBounds {
                page: page_index + 1,
                total,
            });
        }
        let page = doc
            .pages()
            .get(page_index as i32)
            .map_err(|e| PdfError::Pdfium(e.to_string()))?;

        let dim = max_dim_px.clamp(64, 1024) as i32;
        let render_cfg = PdfiumRenderConfig::new()
            .set_maximum_width(dim)
            .set_maximum_height(dim);
        let bitmap = page
            .render_with_config(&render_cfg)
            .map_err(|e| PdfError::Pdfium(e.to_string()))?;
        bitmap
            .as_image()
            .map_err(|e| PdfError::Pdfium(e.to_string()))
    })
}

pub(crate) fn render_loaded_page(
    page: &PdfPage<'_>,
    config: &PdfRenderConfig,
) -> Result<DynamicImage> {
    let dpi = f32::from(config.dpi.clamp(72, 600));
    let scale = dpi / 72.0;

    let mut target_w = (page.width().value * scale).round().max(1.0);
    let mut target_h = (page.height().value * scale).round().max(1.0);

    if let Some(max_edge) = config.max_edge_px {
        let max_edge_f = max_edge.max(256) as f32;
        let longest = target_w.max(target_h);
        if longest > max_edge_f {
            let ratio = max_edge_f / longest;
            target_w = (target_w * ratio).round().max(1.0);
            target_h = (target_h * ratio).round().max(1.0);
        }
    }

    let render_cfg = PdfiumRenderConfig::new()
        .set_target_width(target_w as i32)
        .set_target_height(target_h as i32);
    let bitmap = page
        .render_with_config(&render_cfg)
        .map_err(|e| PdfError::Pdfium(e.to_string()))?;
    bitmap
        .as_image()
        .map_err(|e| PdfError::Pdfium(e.to_string()))
}

/// Split a rendered two-page spread into individual pages in **Arabic RTL reading order**
/// (right page first, then left page).
pub fn split_rtl_spread(image: DynamicImage, mode: SpreadSplitMode) -> Vec<DynamicImage> {
    let w = image.width();
    let h = image.height();
    let should_split = match mode {
        SpreadSplitMode::Off => false,
        SpreadSplitMode::Always => w >= 2,
        SpreadSplitMode::Auto => h > 0 && w >= 2 && (w as f32 / h as f32) >= 1.25,
    };

    if !should_split {
        return vec![image];
    }

    let mid = w / 2;
    let right_page = image.crop_imm(mid, 0, w - mid, h);
    let left_page = image.crop_imm(0, 0, mid, h);
    vec![right_page, left_page]
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn rtl_spread_split_puts_right_half_first() {
        // Landscape image 200x100: left half red, right half blue.
        let mut buf = RgbaImage::new(200, 100);
        for y in 0..100 {
            for x in 0..200 {
                let px = if x < 100 {
                    Rgba([255, 0, 0, 255])
                } else {
                    Rgba([0, 0, 255, 255])
                };
                buf.put_pixel(x, y, px);
            }
        }
        let img = DynamicImage::ImageRgba8(buf);

        // Off keeps intact.
        assert_eq!(split_rtl_spread(img.clone(), SpreadSplitMode::Off).len(), 1);

        // Auto splits landscape (aspect 2.0 >= 1.25) with right (blue) first, left (red) second.
        let halves = split_rtl_spread(img, SpreadSplitMode::Auto);
        assert_eq!(halves.len(), 2);
        assert_eq!(
            halves[0].to_rgba8().get_pixel(10, 10),
            &Rgba([0, 0, 255, 255])
        );
        assert_eq!(
            halves[1].to_rgba8().get_pixel(10, 10),
            &Rgba([255, 0, 0, 255])
        );
    }

    #[test]
    fn auto_spread_split_keeps_portrait_single_page() {
        let img = DynamicImage::ImageRgba8(RgbaImage::new(100, 160));
        assert_eq!(split_rtl_spread(img, SpreadSplitMode::Auto).len(), 1);
    }
}
