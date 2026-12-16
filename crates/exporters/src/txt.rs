//! Plain UTF-8 Arabic text exporter (`.txt`).

use std::path::Path;

use waraqa_ocr_core::{BlockKind, Document, StructuredPage};

use crate::error::Result;
use crate::options::{ExportOptions, Exporter, OutputFormat, ensure_parent_dir};

pub struct TxtExporter;

impl Exporter for TxtExporter {
    fn format(&self) -> OutputFormat {
        OutputFormat::PlainText
    }

    fn export(&self, doc: &Document, output_path: &Path, options: &ExportOptions) -> Result<()> {
        ensure_parent_dir(output_path)?;
        let content = render_txt(doc, options);
        std::fs::write(output_path, content.as_bytes())?;
        Ok(())
    }
}

pub fn render_txt(doc: &Document, options: &ExportOptions) -> String {
    let mut pages_out = Vec::with_capacity(doc.pages.len());

    for page in &doc.pages {
        let body = render_page_txt(page, options.include_headers_footers);
        if body.is_empty() {
            continue;
        }
        if options.include_page_breaks {
            pages_out.push(format!("--- صفحة {} ---\n{body}", page.page_index + 1));
        } else {
            pages_out.push(body);
        }
    }

    pages_out.join("\n\n")
}

fn render_page_txt(page: &StructuredPage, include_headers: bool) -> String {
    if page.blocks.is_empty() {
        return page.plain_text();
    }

    let mut sections = Vec::new();
    let mut footnotes = Vec::new();

    for block in &page.blocks {
        match &block.kind {
            BlockKind::Heading { text, .. }
            | BlockKind::Paragraph { text, .. }
            | BlockKind::Code { text, .. } => {
                let t = text.trim();
                if !t.is_empty() {
                    sections.push(t.to_string());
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
                    sections.push(verses);
                }
            }
            BlockKind::Footnote { text, .. } => {
                let t = text.trim();
                if !t.is_empty() {
                    footnotes.push(t.to_string());
                }
            }
            BlockKind::Table { rows, .. } => {
                let txt = rows
                    .iter()
                    .map(|r| r.join(" | "))
                    .collect::<Vec<_>>()
                    .join("\n");
                if !txt.is_empty() {
                    sections.push(txt);
                }
            }
            BlockKind::HeaderFooter { text, .. } => {
                if include_headers && !text.trim().is_empty() {
                    sections.push(format!("[{}]", text.trim()));
                }
            }
        }
    }

    if !footnotes.is_empty() {
        sections.push(format!("__________\n{}", footnotes.join("\n")));
    }

    sections.join("\n\n")
}
