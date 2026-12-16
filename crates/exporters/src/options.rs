use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use waraqa_ocr_core::Document;

use crate::error::{ExportError, Result};

/// Supported output formats for converted Arabic books and documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OutputFormat {
    PlainText,
    Markdown,
    Html,
    Docx,
    Epub,
    SearchablePdf,
    Json,
    Jsonl,
}

impl OutputFormat {
    /// File extension (without leading dot).
    pub const fn extension(self) -> &'static str {
        match self {
            Self::PlainText => "txt",
            Self::Markdown => "md",
            Self::Html => "html",
            Self::Docx => "docx",
            Self::Epub => "epub",
            Self::SearchablePdf => "pdf",
            Self::Json => "json",
            Self::Jsonl => "jsonl",
        }
    }

    /// Arabic display label for UI checkboxes and menus.
    pub const fn label_ar(self) -> &'static str {
        match self {
            Self::PlainText => "نص عادي (.txt)",
            Self::Markdown => "ماركداون (.md)",
            Self::Html => "صفحة ويب عربية (.html)",
            Self::Docx => "مستند وورد (.docx)",
            Self::Epub => "كتاب إلكتروني (.epub)",
            Self::SearchablePdf => "PDF قابل للبحث (.pdf)",
            Self::Json => "بيانات مهيكلة (.json)",
            Self::Jsonl => "أسطر JSON (.jsonl)",
        }
    }

    /// Stable CLI/API identifier string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PlainText => "txt",
            Self::Markdown => "md",
            Self::Html => "html",
            Self::Docx => "docx",
            Self::Epub => "epub",
            Self::SearchablePdf => "searchable-pdf",
            Self::Json => "json",
            Self::Jsonl => "jsonl",
        }
    }
}

impl std::str::FromStr for OutputFormat {
    type Err = ExportError;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "txt" | "text" | "plain-text" | "plaintext" => Ok(Self::PlainText),
            "md" | "markdown" => Ok(Self::Markdown),
            "html" | "htm" => Ok(Self::Html),
            "docx" | "word" => Ok(Self::Docx),
            "epub" | "epub3" => Ok(Self::Epub),
            "pdf" | "searchable-pdf" | "searchable_pdf" | "spdf" => Ok(Self::SearchablePdf),
            "json" => Ok(Self::Json),
            "jsonl" | "ndjson" => Ok(Self::Jsonl),
            other => Err(ExportError::InvalidConfig(format!(
                "unknown export format '{other}'; expected txt, md, html, docx, epub, searchable-pdf, json, or jsonl"
            ))),
        }
    }
}

/// Shared configuration passed to all exporters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportOptions {
    /// Include page break dividers / page numbers between pages.
    pub include_page_breaks: bool,
    /// Include running headers and standalone page numbers (excluded by default).
    pub include_headers_footers: bool,
    /// Override document title (falls back to `doc.title` -> filename -> `"كتاب عربي"`).
    pub book_title: Option<String>,
    /// Override author metadata.
    pub book_author: Option<String>,
    /// Target DPI when re-rendering scanned pages for Searchable PDF.
    pub searchable_pdf_dpi: u16,
    /// JPEG quality (`50..=95`) for embedded scanned page images in Searchable PDF.
    pub searchable_pdf_jpeg_quality: u8,
    /// Optional explicit PDFium shared library path for Searchable PDF page rendering.
    pub pdfium_path: Option<PathBuf>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            include_page_breaks: true,
            include_headers_footers: false,
            book_title: None,
            book_author: None,
            searchable_pdf_dpi: 180,
            searchable_pdf_jpeg_quality: 82,
            pdfium_path: None,
        }
    }
}

impl ExportOptions {
    pub fn resolved_title(&self, doc: &Document) -> String {
        if let Some(t) = &self.book_title
            && !t.trim().is_empty()
        {
            return t.trim().to_string();
        }
        if let Some(t) = &doc.title
            && !t.trim().is_empty()
        {
            return t.trim().to_string();
        }
        if let Some(src) = &doc.source_path
            && let Some(stem) = src.file_stem().and_then(|s| s.to_str())
            && !stem.trim().is_empty()
        {
            return stem.trim().to_string();
        }
        "كتاب عربي".to_string()
    }

    pub fn resolved_author(&self, doc: &Document) -> String {
        if let Some(a) = &self.book_author
            && !a.trim().is_empty()
        {
            return a.trim().to_string();
        }
        if let Some(a) = &doc.author
            && !a.trim().is_empty()
        {
            return a.trim().to_string();
        }
        "غير محدد".to_string()
    }
}

/// Summary of one generated output file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedFile {
    pub format: OutputFormat,
    pub path: PathBuf,
    pub size_bytes: u64,
}

/// Common interface implemented by every format exporter in `waraqa-exporters`.
pub trait Exporter {
    fn format(&self) -> OutputFormat;
    fn export(&self, doc: &Document, output_path: &Path, options: &ExportOptions) -> Result<()>;
}

pub(crate) fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn ensure_parent_dir(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}
