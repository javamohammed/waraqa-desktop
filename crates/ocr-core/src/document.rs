//! Unified structured Document AST representing an Arabic / classical *turath* book
//! after OCR and layout analysis.
//!
//! All exporters in Stage 4 (`Markdown`, `TXT`, `HTML`, `DOCX`, `EPUB`, `Searchable PDF`,
//! `JSON`/`JSONL`) consume this single unified representation.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::types::{BoundingBox, PipelineMode, RecognizedLine, RecognizedPage};

/// Semantic role of a detected text line or block on an Arabic / classical *turath* page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SemanticRole {
    /// Standard running body text.
    #[default]
    Body,
    /// Classical base text (*matn* / متن) set apart from commentary.
    Matn,
    /// Commentary (*sharh* / شرح) explaining the *matn*.
    Sharh,
    /// Margin commentary / *hawashi* (حاشية / هامش جانبي).
    Marginalia,
    /// Chapter, section, or book heading.
    Heading,
    /// Running page header repeated across pages.
    Header,
    /// Standalone page number.
    PageNumber,
    /// Bottom-of-page footnote (حاشية سفلية).
    Footnote,
    /// One half (*shatr*) of an Arabic verse couplet (*bayt*).
    Poetry,
    /// Figure or table caption.
    Caption,
    /// Text inside a table region.
    Table,
    /// Text embedded inside a figure or illustration.
    FigureText,
    /// Source code / LTR technical snippet.
    Code,
    /// Ornaments, stamps, watermarks excluded from running text.
    Other,
}

impl SemanticRole {
    /// Canonical lowercase string matching Waraqa's `roles.py` schema.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Body => "body",
            Self::Matn => "matn",
            Self::Sharh => "sharh",
            Self::Marginalia => "marginalia",
            Self::Heading => "heading",
            Self::Header => "header",
            Self::PageNumber => "pagenum",
            Self::Footnote => "footnote",
            Self::Poetry => "poetry",
            Self::Caption => "caption",
            Self::Table => "table",
            Self::FigureText => "figure_text",
            Self::Code => "code",
            Self::Other => "other",
        }
    }

    /// Map a raw `book/layout.onnx` region label to its corresponding [`SemanticRole`].
    pub fn from_layout_label(label: &str) -> Self {
        match label {
            "text" | "list_item" | "formula" | "form" | "key_value_region" | "document_index" => {
                Self::Body
            }
            "section_header" | "title" => Self::Heading,
            "page_header" => Self::Header,
            "page_footer" => Self::PageNumber,
            "footnote" => Self::Footnote,
            "caption" => Self::Caption,
            "table" => Self::Table,
            "picture" => Self::FigureText,
            "code" => Self::Code,
            "matn" => Self::Matn,
            "sharh" => Self::Sharh,
            "marginalia" => Self::Marginalia,
            _ => Self::Other,
        }
    }

    /// Whether lines with this role are excluded from main running prose flow.
    pub const fn is_out_of_flow(self) -> bool {
        matches!(
            self,
            Self::Header | Self::PageNumber | Self::FigureText | Self::Other | Self::Table
        )
    }

    /// Whether lines with this role must never be paired as Arabic poetry hemistichs.
    pub const fn never_verse(self) -> bool {
        matches!(
            self,
            Self::Code | Self::Table | Self::FigureText | Self::PageNumber | Self::Marginalia
        )
    }
}

/// One visual layout region detected by `book/layout.onnx` (RT-DETRv2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutRegion {
    /// Raw model label (e.g. `"section_header"`, `"matn"`, `"sharh"`, `"footnote"`).
    pub label: String,
    /// Mapped semantic role.
    pub role: SemanticRole,
    /// Bounding box in oriented page pixels.
    pub bounds: BoundingBox,
    /// Sigmoid confidence score (`0.0..=1.0`).
    pub score: f32,
}

/// A paired Arabic poetry verse (*bayt*): right hemistich (*sadr* / الصدر) + left hemistich (*ajuz* / العجز).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PoetryCouplet {
    pub right_hemistich: RecognizedLine,
    pub left_hemistich: RecognizedLine,
}

/// Semantic content of a layout block on a structured page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BlockKind {
    Heading {
        level: u8,
        text: String,
        lines: Vec<RecognizedLine>,
    },
    Paragraph {
        role: SemanticRole,
        text: String,
        lines: Vec<RecognizedLine>,
    },
    Poetry {
        couplets: Vec<PoetryCouplet>,
    },
    Footnote {
        text: String,
        lines: Vec<RecognizedLine>,
    },
    Table {
        rows: Vec<Vec<String>>,
        lines: Vec<RecognizedLine>,
    },
    Code {
        text: String,
        lines: Vec<RecognizedLine>,
    },
    HeaderFooter {
        role: SemanticRole,
        text: String,
        lines: Vec<RecognizedLine>,
    },
}

/// One positioned semantic block on a page, in Arabic RTL reading order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutBlock {
    pub kind: BlockKind,
    pub bounds: BoundingBox,
}

impl LayoutBlock {
    /// Primary semantic role of this block.
    pub fn role(&self) -> SemanticRole {
        match &self.kind {
            BlockKind::Heading { .. } => SemanticRole::Heading,
            BlockKind::Paragraph { role, .. } => *role,
            BlockKind::Poetry { .. } => SemanticRole::Poetry,
            BlockKind::Footnote { .. } => SemanticRole::Footnote,
            BlockKind::Table { .. } => SemanticRole::Table,
            BlockKind::Code { .. } => SemanticRole::Code,
            BlockKind::HeaderFooter { role, .. } => *role,
        }
    }
}

/// A line paired with its assigned semantic role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnnotatedLine {
    pub line: RecognizedLine,
    pub role: SemanticRole,
}

/// Complete structured representation of a single book page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructuredPage {
    pub page_index: usize,
    pub width: u32,
    pub height: u32,
    pub rotation: u16,
    pub elapsed_ms: u64,
    pub layout_mode: PipelineMode,
    /// Raw layout regions detected by `layout.onnx` (empty in `FastLines` mode).
    pub regions: Vec<LayoutRegion>,
    /// All recognized lines in Arabic RTL reading order with semantic roles.
    pub lines: Vec<AnnotatedLine>,
    /// Grouped high-level semantic blocks in Arabic RTL reading order.
    pub blocks: Vec<LayoutBlock>,
}

impl StructuredPage {
    /// Mean OCR confidence across all recognized lines on this page (`0.0..=1.0`).
    pub fn mean_confidence(&self) -> f32 {
        if self.lines.is_empty() {
            return 0.0;
        }
        let sum: f32 = self.lines.iter().map(|a| a.line.confidence).sum();
        sum / self.lines.len() as f32
    }

    /// Convert back to a plain [`RecognizedPage`] for backwards-compatible consumers.
    pub fn to_recognized_page(&self) -> RecognizedPage {
        RecognizedPage {
            page_index: self.page_index,
            width: self.width,
            height: self.height,
            rotation: self.rotation,
            lines: self.lines.iter().map(|a| a.line.clone()).collect(),
            elapsed_ms: self.elapsed_ms,
        }
    }

    /// Render this page as clean plain Arabic text (excluding running headers/page numbers when structured).
    pub fn plain_text(&self) -> String {
        if self.blocks.is_empty() {
            return self
                .lines
                .iter()
                .map(|a| a.line.text.trim())
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
        }

        let mut parts = Vec::new();
        for block in &self.blocks {
            match &block.kind {
                BlockKind::Heading { text, .. }
                | BlockKind::Paragraph { text, .. }
                | BlockKind::Footnote { text, .. }
                | BlockKind::Code { text, .. } => {
                    if !text.trim().is_empty() {
                        parts.push(text.trim().to_string());
                    }
                }
                BlockKind::Poetry { couplets } => {
                    let verses = couplets
                        .iter()
                        .map(|c| {
                            format!(
                                "{}  ***  {}",
                                c.right_hemistich.text.trim(),
                                c.left_hemistich.text.trim()
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    if !verses.is_empty() {
                        parts.push(verses);
                    }
                }
                BlockKind::Table { rows, .. } => {
                    let table_txt = rows
                        .iter()
                        .map(|r| r.join(" | "))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if !table_txt.is_empty() {
                        parts.push(table_txt);
                    }
                }
                BlockKind::HeaderFooter { .. } => {}
            }
        }
        parts.join("\n\n")
    }

    /// Render this page as structured Arabic Markdown preserving headings, *matn*, *sharh*,
    /// *marginalia*, poetry couplets, tables, and footnotes.
    pub fn to_markdown(&self) -> String {
        let mut out = Vec::new();
        let mut footnotes = Vec::new();

        for block in &self.blocks {
            match &block.kind {
                BlockKind::Heading { level, text, .. } => {
                    let hashes = "#".repeat((*level).clamp(1, 6) as usize);
                    out.push(format!("{hashes} {}", text.trim()));
                }
                BlockKind::Paragraph { role, text, .. } => {
                    let trimmed = text.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    match role {
                        SemanticRole::Matn => {
                            let quoted = trimmed
                                .lines()
                                .map(|l| format!("> {l}"))
                                .collect::<Vec<_>>()
                                .join("\n");
                            out.push(quoted);
                        }
                        SemanticRole::Marginalia => {
                            out.push(format!("> *[هامش]* {trimmed}"));
                        }
                        SemanticRole::Caption => {
                            out.push(format!("*{trimmed}*"));
                        }
                        _ => out.push(trimmed.to_string()),
                    }
                }
                BlockKind::Poetry { couplets } => {
                    let mut rows = vec![
                        "| الصدر | العجز |".to_string(),
                        "| ---: | :--- |".to_string(),
                    ];
                    for c in couplets {
                        rows.push(format!(
                            "| {} | {} |",
                            c.right_hemistich.text.trim().replace('|', "\\|"),
                            c.left_hemistich.text.trim().replace('|', "\\|")
                        ));
                    }
                    out.push(rows.join("\n"));
                }
                BlockKind::Footnote { text, .. } => {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        footnotes.push(trimmed.to_string());
                    }
                }
                BlockKind::Table { rows, .. } => {
                    if let Some((first, rest)) = rows.split_first() {
                        let cols = first.len().max(1);
                        let mut lines = Vec::new();
                        lines.push(format!("| {} |", first.join(" | ")));
                        lines.push(format!("|{}|", vec![" --- "; cols].join("|")));
                        for r in rest {
                            lines.push(format!("| {} |", r.join(" | ")));
                        }
                        out.push(lines.join("\n"));
                    }
                }
                BlockKind::Code { text, .. } => {
                    out.push(format!("```\n{}\n```", text.trim()));
                }
                BlockKind::HeaderFooter { .. } => {}
            }
        }

        if !footnotes.is_empty() {
            let fn_block = footnotes
                .into_iter()
                .map(|f| format!("- {f}"))
                .collect::<Vec<_>>()
                .join("\n");
            out.push(format!("---\n**الحواشي:**\n{fn_block}"));
        }

        out.join("\n\n")
    }
}

/// Unified root Document AST for a full converted Arabic book or document.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Document {
    pub title: Option<String>,
    pub author: Option<String>,
    pub source_path: Option<PathBuf>,
    pub pages: Vec<StructuredPage>,
    pub total_elapsed_ms: u64,
}

impl Document {
    /// Render the entire document as clean Markdown with optional page break markers.
    pub fn to_markdown(&self, include_page_breaks: bool) -> String {
        let mut sections = Vec::new();
        if let Some(title) = &self.title
            && !title.trim().is_empty()
        {
            sections.push(format!("# {}", title.trim()));
        }

        for page in &self.pages {
            let md = page.to_markdown();
            if md.trim().is_empty() {
                continue;
            }
            if include_page_breaks {
                sections.push(format!("<!-- صفحة {} -->\n\n{md}", page.page_index + 1));
            } else {
                sections.push(md);
            }
        }
        sections.join("\n\n---\n\n")
    }

    /// Render the entire document as plain Arabic text with optional page dividers.
    pub fn plain_text(&self, include_page_markers: bool) -> String {
        if !include_page_markers {
            return self
                .pages
                .iter()
                .map(StructuredPage::plain_text)
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
        }
        self.pages
            .iter()
            .map(|p| format!("--- صفحة {} ---\n{}", p.page_index + 1, p.plain_text()))
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}
