//! Structured Arabic Markdown exporter (`.md`).

use std::path::Path;

use waraqa_ocr_core::Document;

use crate::error::Result;
use crate::options::{ExportOptions, Exporter, OutputFormat, ensure_parent_dir};

pub struct MarkdownExporter;

impl Exporter for MarkdownExporter {
    fn format(&self) -> OutputFormat {
        OutputFormat::Markdown
    }

    fn export(&self, doc: &Document, output_path: &Path, options: &ExportOptions) -> Result<()> {
        ensure_parent_dir(output_path)?;
        let content = render_markdown(doc, options);
        std::fs::write(output_path, content.as_bytes())?;
        Ok(())
    }
}

pub fn render_markdown(doc: &Document, options: &ExportOptions) -> String {
    let title = options.resolved_title(doc);
    let author = options.resolved_author(doc);

    let mut sections = Vec::new();
    sections.push(format!(
        "# {title}\n\n*المؤلف:* {author} · *عدد الصفحات:* {}",
        doc.pages.len()
    ));

    for page in &doc.pages {
        let md = page.to_markdown();
        if md.trim().is_empty() {
            continue;
        }
        if options.include_page_breaks {
            sections.push(format!("<!-- صفحة {} -->\n\n{md}", page.page_index + 1));
        } else {
            sections.push(md);
        }
    }

    sections.join("\n\n---\n\n")
}
