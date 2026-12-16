//! Standalone Arabic RTL HTML5 book reader exporter (`.html`) with auto-generated TOC,
//! classical *turath* styling (*matn*, *sharh*, *marginalia*, poetry couplets, footnotes),
//! and clean print layout.

use std::fmt::Write as _;
use std::path::Path;

use waraqa_ocr_core::{BlockKind, Document, SemanticRole};

use crate::error::Result;
use crate::options::{ExportOptions, Exporter, OutputFormat, ensure_parent_dir, escape_xml};

pub struct HtmlExporter;

impl Exporter for HtmlExporter {
    fn format(&self) -> OutputFormat {
        OutputFormat::Html
    }

    fn export(&self, doc: &Document, output_path: &Path, options: &ExportOptions) -> Result<()> {
        ensure_parent_dir(output_path)?;
        let html = render_html(doc, options);
        std::fs::write(output_path, html.as_bytes())?;
        Ok(())
    }
}

pub fn render_html(doc: &Document, options: &ExportOptions) -> String {
    let title = options.resolved_title(doc);
    let author = options.resolved_author(doc);

    // Collect headings for an automatic interactive TOC.
    let mut toc_items: Vec<(String, String)> = Vec::new();
    let mut heading_counter = 0usize;

    let mut body = String::new();
    for page in &doc.pages {
        let page_num = page.page_index + 1;
        let _ = writeln!(body, "<article class=\"book-page\" id=\"page-{page_num}\">");
        if options.include_page_breaks {
            let _ = writeln!(body, "  <div class=\"page-badge\">صفحة {page_num}</div>");
        }

        let mut footnotes = Vec::new();
        for block in &page.blocks {
            match &block.kind {
                BlockKind::Heading { level, text, .. } => {
                    let t = text.trim();
                    if t.is_empty() {
                        continue;
                    }
                    heading_counter += 1;
                    let anchor = format!("sec-{heading_counter}");
                    toc_items.push((anchor.clone(), t.to_string()));
                    let tag = format!("h{}", (*level).clamp(2, 6));
                    let _ = writeln!(
                        body,
                        "  <{tag} id=\"{anchor}\" class=\"section-heading\">{}</{tag}>",
                        escape_xml(t)
                    );
                }
                BlockKind::Paragraph { role, text, .. } => {
                    let t = text.trim();
                    if t.is_empty() {
                        continue;
                    }
                    let cls = match role {
                        SemanticRole::Matn => "block-matn",
                        SemanticRole::Sharh => "block-sharh",
                        SemanticRole::Marginalia => "block-marginalia",
                        SemanticRole::Caption => "block-caption",
                        _ => "block-body",
                    };
                    let html_text = escape_xml(t).replace('\n', "<br/>");
                    let _ = writeln!(body, "  <p class=\"{cls}\">{html_text}</p>");
                }
                BlockKind::Poetry { couplets } => {
                    let _ = writeln!(body, "  <div class=\"poetry-block\">");
                    for c in couplets {
                        let _ = writeln!(
                            body,
                            "    <div class=\"couplet\"><span class=\"sadr\">{}</span><span class=\"ajuz\">{}</span></div>",
                            escape_xml(c.right_hemistich.text.trim()),
                            escape_xml(c.left_hemistich.text.trim())
                        );
                    }
                    let _ = writeln!(body, "  </div>");
                }
                BlockKind::Footnote { text, .. } => {
                    let t = text.trim();
                    if !t.is_empty() {
                        footnotes.push(t.to_string());
                    }
                }
                BlockKind::Table { rows, .. } => {
                    let _ = writeln!(body, "  <table class=\"data-table\"><tbody>");
                    for row in rows {
                        let _ = write!(body, "    <tr>");
                        for cell in row {
                            let _ = write!(body, "<td>{}</td>", escape_xml(cell.trim()));
                        }
                        let _ = writeln!(body, "</tr>");
                    }
                    let _ = writeln!(body, "  </tbody></table>");
                }
                BlockKind::Code { text, .. } => {
                    let _ = writeln!(
                        body,
                        "  <pre class=\"code-block\" dir=\"ltr\"><code>{}</code></pre>",
                        escape_xml(text.trim())
                    );
                }
                BlockKind::HeaderFooter { text, .. } => {
                    if options.include_headers_footers && !text.trim().is_empty() {
                        let _ = writeln!(
                            body,
                            "  <div class=\"running-meta\">{}</div>",
                            escape_xml(text.trim())
                        );
                    }
                }
            }
        }

        if !footnotes.is_empty() {
            let _ = writeln!(body, "  <aside class=\"footnotes\">");
            for f in footnotes {
                let _ = writeln!(body, "    <p>{}</p>", escape_xml(&f).replace('\n', "<br/>"));
            }
            let _ = writeln!(body, "  </aside>");
        }
        let _ = writeln!(body, "</article>");
    }

    let toc_html = if toc_items.is_empty() {
        String::new()
    } else {
        let mut s = String::from("<nav class=\"toc\"><h2>فهرس المحتويات</h2><ul>\n");
        for (anchor, label) in toc_items {
            let _ = writeln!(
                s,
                "  <li><a href=\"#{anchor}\">{}</a></li>",
                escape_xml(&label)
            );
        }
        s.push_str("</ul></nav>");
        s
    };

    format!(
        r#"<!doctype html>
<html lang="ar" dir="rtl">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>{title_esc}</title>
  <style>
    :root {{
      --bg: #f6f2e8;
      --paper: #fffdf8;
      --ink: #1c1917;
      --muted: #6b6359;
      --accent: #14533f;
      --border: #e4dccb;
    }}
    body {{
      margin: 0;
      padding: 2rem 1rem;
      background: var(--bg);
      color: var(--ink);
      font-family: "Amiri", "Traditional Arabic", "Noto Naskh Arabic", "Segoe UI", serif;
      font-size: 20px;
      line-height: 2;
    }}
    .container {{
      max-width: 820px;
      margin: 0 auto;
    }}
    header.book-header {{
      text-align: center;
      padding: 1.5rem 1rem 2rem;
      border-bottom: 2px solid var(--accent);
      margin-bottom: 2rem;
    }}
    header.book-header h1 {{
      margin: 0 0 0.5rem;
      color: var(--accent);
      font-size: 2rem;
    }}
    header.book-header .meta {{
      color: var(--muted);
      font-size: 0.95rem;
    }}
    nav.toc {{
      background: var(--paper);
      border: 1px solid var(--border);
      border-radius: 12px;
      padding: 1.25rem 1.75rem;
      margin-bottom: 2rem;
    }}
    nav.toc h2 {{
      margin-top: 0;
      color: var(--accent);
      font-size: 1.25rem;
    }}
    nav.toc a {{
      color: var(--ink);
      text-decoration: none;
    }}
    nav.toc a:hover {{
      color: var(--accent);
      text-decoration: underline;
    }}
    article.book-page {{
      background: var(--paper);
      border: 1px solid var(--border);
      border-radius: 12px;
      padding: 2rem 2.25rem;
      margin-bottom: 1.75rem;
      box-shadow: 0 4px 16px rgba(0, 0, 0, 0.04);
    }}
    .page-badge {{
      text-align: left;
      font-size: 0.85rem;
      color: var(--muted);
      margin-bottom: 0.75rem;
    }}
    .section-heading {{
      color: var(--accent);
      border-bottom: 1px solid var(--border);
      padding-bottom: 0.35rem;
      margin-top: 1.2rem;
    }}
    .block-matn {{
      background: #f5f0e2;
      border-right: 4px solid var(--accent);
      padding: 0.9rem 1.25rem;
      border-radius: 6px;
      font-weight: 600;
    }}
    .block-marginalia {{
      background: #faf7f0;
      border-right: 3px dashed #b45309;
      padding: 0.75rem 1rem;
      font-size: 0.92em;
      color: #44403c;
    }}
    .block-caption {{
      text-align: center;
      font-style: italic;
      color: var(--muted);
    }}
    .poetry-block {{
      margin: 1.25rem auto;
      max-width: 680px;
    }}
    .couplet {{
      display: grid;
      grid-template-columns: 1fr 1fr;
      gap: 2rem;
      padding: 0.25rem 0;
    }}
    .couplet .sadr {{ text-align: right; }}
    .couplet .ajuz {{ text-align: left; }}
    .footnotes {{
      margin-top: 1.5rem;
      padding-top: 0.75rem;
      border-top: 1px solid var(--border);
      font-size: 0.85em;
      line-height: 1.7;
      color: #44403c;
    }}
    .data-table {{
      width: 100%;
      border-collapse: collapse;
      margin: 1rem 0;
    }}
    .data-table td {{
      border: 1px solid var(--border);
      padding: 0.5rem 0.75rem;
    }}
    .code-block {{
      background: #f3f4f6;
      padding: 1rem;
      border-radius: 8px;
      overflow-x: auto;
      font-size: 0.85rem;
    }}
    @media print {{
      body {{ background: #fff; padding: 0; }}
      article.book-page {{
        border: none;
        box-shadow: none;
        page-break-after: always;
      }}
    }}
  </style>
</head>
<body>
  <div class="container">
    <header class="book-header">
      <h1>{title_esc}</h1>
      <div class="meta">المؤلف: {author_esc} · عدد الصفحات: {page_count} · مُنتَج بواسطة تطبيق ورقة</div>
    </header>
    {toc_html}
    {body}
  </div>
</body>
</html>
"#,
        title_esc = escape_xml(&title),
        author_esc = escape_xml(&author),
        page_count = doc.pages.len(),
    )
}
