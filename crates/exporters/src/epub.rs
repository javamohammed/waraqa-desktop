//! Native Arabic RTL EPUB 3.0 exporter (`.epub`) built in pure Rust.
//!
//! Writes an uncompressed `mimetype` entry first (per EPUB 3 spec), sets
//! `<dc:language>ar</dc:language>` and `<spine page-progression-direction="rtl">`,
//! and builds an interactive Arabic Table of Contents (`nav.xhtml` + `toc.ncx`)
//! automatically from detected headings.

use std::fmt::Write as _;
use std::fs::File;
use std::io::Write as _;
use std::path::Path;

use waraqa_ocr_core::{BlockKind, Document, SemanticRole, StructuredPage};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::error::Result;
use crate::options::{ExportOptions, Exporter, OutputFormat, ensure_parent_dir, escape_xml};

pub struct EpubExporter;

impl Exporter for EpubExporter {
    fn format(&self) -> OutputFormat {
        OutputFormat::Epub
    }

    fn export(&self, doc: &Document, output_path: &Path, options: &ExportOptions) -> Result<()> {
        ensure_parent_dir(output_path)?;
        let file = File::create(output_path)?;
        let mut zip = ZipWriter::new(file);

        let title = options.resolved_title(doc);
        let author = options.resolved_author(doc);
        let book_id = format!(
            "urn:waraqa:book:{:016x}",
            simple_hash(&title, doc.pages.len())
        );

        // 1. EPUB 3 requires `mimetype` as the very first entry, UNCOMPRESSED (Stored).
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file("mimetype", stored)?;
        zip.write_all(b"application/epub+zip")?;

        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        // 2. META-INF/container.xml
        write_entry(&mut zip, "META-INF/container.xml", CONTAINER_XML, deflated)?;

        // 3. OEBPS/styles.css
        write_entry(&mut zip, "OEBPS/styles.css", EPUB_CSS, deflated)?;

        // 4. Build per-page XHTML files and collect TOC entries from detected headings.
        let mut spine_files: Vec<(String, String)> = Vec::new();
        let mut toc_entries: Vec<(String, String)> = Vec::new();
        let mut heading_idx = 0usize;

        for (i, page) in doc.pages.iter().enumerate() {
            let item_id = format!("page_{:04}", i + 1);
            let href = format!("{item_id}.xhtml");
            let xhtml = render_page_xhtml(
                page,
                &title,
                options,
                &href,
                &mut heading_idx,
                &mut toc_entries,
            );
            write_entry(&mut zip, &format!("OEBPS/{href}"), &xhtml, deflated)?;
            spine_files.push((item_id, href));
        }

        // Fallback TOC if the scanned document had no detected section headings.
        if toc_entries.is_empty() {
            for (i, (_, href)) in spine_files.iter().enumerate() {
                toc_entries.push((href.clone(), format!("صفحة {}", i + 1)));
            }
        }

        // 5. OEBPS/nav.xhtml (EPUB 3 Navigation Document)
        let nav_xhtml = build_nav_xhtml(&title, &toc_entries);
        write_entry(&mut zip, "OEBPS/nav.xhtml", &nav_xhtml, deflated)?;

        // 6. OEBPS/toc.ncx (EPUB 2 backwards compatibility)
        let ncx = build_toc_ncx(&book_id, &title, &toc_entries);
        write_entry(&mut zip, "OEBPS/toc.ncx", &ncx, deflated)?;

        // 7. OEBPS/content.opf (RTL page progression!)
        let opf = build_content_opf(&book_id, &title, &author, &spine_files);
        write_entry(&mut zip, "OEBPS/content.opf", &opf, deflated)?;

        zip.finish()?;
        Ok(())
    }
}

fn write_entry(
    zip: &mut ZipWriter<File>,
    name: &str,
    content: &str,
    opts: SimpleFileOptions,
) -> Result<()> {
    zip.start_file(name, opts)?;
    zip.write_all(content.as_bytes())?;
    Ok(())
}

fn simple_hash(title: &str, pages: usize) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325 ^ (pages as u64);
    for b in title.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn render_page_xhtml(
    page: &StructuredPage,
    book_title: &str,
    options: &ExportOptions,
    href: &str,
    heading_idx: &mut usize,
    toc_entries: &mut Vec<(String, String)>,
) -> String {
    let mut body = String::new();
    let page_num = page.page_index + 1;

    if options.include_page_breaks {
        let _ = writeln!(body, "  <div class=\"page-num\">صفحة {page_num}</div>");
    }

    let mut footnotes = Vec::new();
    for block in &page.blocks {
        match &block.kind {
            BlockKind::Heading { level, text, .. } => {
                let t = text.trim();
                if t.is_empty() {
                    continue;
                }
                *heading_idx += 1;
                let anchor = format!("h-{}", *heading_idx);
                toc_entries.push((format!("{href}#{anchor}"), t.to_string()));
                let tag = format!("h{}", (*level).clamp(1, 6));
                let _ = writeln!(body, "  <{tag} id=\"{anchor}\">{}</{tag}>", escape_xml(t));
            }
            BlockKind::Paragraph { role, text, .. } => {
                let t = text.trim();
                if t.is_empty() {
                    continue;
                }
                let cls = match role {
                    SemanticRole::Matn => "matn",
                    SemanticRole::Marginalia => "marginalia",
                    SemanticRole::Caption => "caption",
                    _ => "body-p",
                };
                let html = escape_xml(t).replace('\n', "<br/>");
                let _ = writeln!(body, "  <p class=\"{cls}\">{html}</p>");
            }
            BlockKind::Poetry { couplets } => {
                let _ = writeln!(body, "  <table class=\"poetry\"><tbody>");
                for c in couplets {
                    let _ = writeln!(
                        body,
                        "    <tr><td class=\"sadr\">{}</td><td class=\"ajuz\">{}</td></tr>",
                        escape_xml(c.right_hemistich.text.trim()),
                        escape_xml(c.left_hemistich.text.trim())
                    );
                }
                let _ = writeln!(body, "  </tbody></table>");
            }
            BlockKind::Footnote { text, .. } => {
                if !text.trim().is_empty() {
                    footnotes.push(text.trim().to_string());
                }
            }
            BlockKind::Table { rows, .. } => {
                let _ = writeln!(body, "  <table class=\"data-table\"><tbody>");
                for r in rows {
                    let _ = write!(body, "    <tr>");
                    for cell in r {
                        let _ = write!(body, "<td>{}</td>", escape_xml(cell.trim()));
                    }
                    let _ = writeln!(body, "</tr>");
                }
                let _ = writeln!(body, "  </tbody></table>");
            }
            BlockKind::Code { text, .. } => {
                let _ = writeln!(
                    body,
                    "  <pre dir=\"ltr\"><code>{}</code></pre>",
                    escape_xml(text.trim())
                );
            }
            BlockKind::HeaderFooter { text, .. } => {
                if options.include_headers_footers && !text.trim().is_empty() {
                    let _ = writeln!(
                        body,
                        "  <p class=\"running\">{}</p>",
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

    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="ar" lang="ar" dir="rtl">
<head>
  <meta charset="utf-8"/>
  <title>{title} — صفحة {page_num}</title>
  <link rel="stylesheet" type="text/css" href="styles.css"/>
</head>
<body>
{body}
</body>
</html>"#,
        title = escape_xml(book_title),
    )
}

fn build_nav_xhtml(title: &str, toc_entries: &[(String, String)]) -> String {
    let mut items = String::new();
    for (href, label) in toc_entries {
        let _ = writeln!(
            items,
            "      <li><a href=\"{}\">{}</a></li>",
            escape_xml(href),
            escape_xml(label)
        );
    }
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" xml:lang="ar" lang="ar" dir="rtl">
<head>
  <meta charset="utf-8"/>
  <title>فهرس المحتويات — {title_esc}</title>
  <link rel="stylesheet" type="text/css" href="styles.css"/>
</head>
<body>
  <nav epub:type="toc" id="toc">
    <h1>فهرس المحتويات</h1>
    <ol>
{items}
    </ol>
  </nav>
</body>
</html>"#,
        title_esc = escape_xml(title),
    )
}

fn build_toc_ncx(book_id: &str, title: &str, toc_entries: &[(String, String)]) -> String {
    let mut nav_points = String::new();
    for (idx, (href, label)) in toc_entries.iter().enumerate() {
        let order = idx + 1;
        let _ = writeln!(
            nav_points,
            "    <navPoint id=\"navPoint-{order}\" playOrder=\"{order}\"><navLabel><text>{}</text></navLabel><content src=\"{}\"/></navPoint>",
            escape_xml(label),
            escape_xml(href)
        );
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <head>
    <meta name="dtb:uid" content="{book_id}"/>
  </head>
  <docTitle><text>{title_esc}</text></docTitle>
  <navMap>
{nav_points}
  </navMap>
</ncx>"#,
        title_esc = escape_xml(title),
    )
}

fn build_content_opf(
    book_id: &str,
    title: &str,
    author: &str,
    spine_files: &[(String, String)],
) -> String {
    let mut manifest = String::new();
    let mut spine = String::new();
    for (id, href) in spine_files {
        let _ = writeln!(
            manifest,
            "    <item id=\"{id}\" href=\"{href}\" media-type=\"application/xhtml+xml\"/>"
        );
        let _ = writeln!(spine, "    <itemref idref=\"{id}\"/>");
    }

    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="BookId" xml:lang="ar" dir="rtl">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="BookId">{book_id}</dc:identifier>
    <dc:title>{title_esc}</dc:title>
    <dc:creator>{author_esc}</dc:creator>
    <dc:language>ar</dc:language>
    <meta property="dcterms:modified">2026-01-01T00:00:00Z</meta>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="css" href="styles.css" media-type="text/css"/>
{manifest}
  </manifest>
  <spine toc="ncx" page-progression-direction="rtl">
{spine}
  </spine>
</package>"#,
        title_esc = escape_xml(title),
        author_esc = escape_xml(author),
    )
}

const CONTAINER_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;

const EPUB_CSS: &str = r#"
html, body {
  direction: rtl;
  text-align: right;
  font-family: "Amiri", "Traditional Arabic", "Noto Naskh Arabic", serif;
  line-height: 1.9;
  margin: 0.8em;
}
h1, h2, h3 { color: #14533f; }
.page-num { text-align: left; font-size: 0.8em; color: #78716c; margin-bottom: 0.6em; }
.matn { background: #f5f0e2; border-right: 4px solid #14533f; padding: 0.6em 0.9em; font-weight: bold; }
.marginalia { background: #faf7f0; border-right: 3px dashed #b45309; padding: 0.5em 0.8em; font-size: 0.9em; }
.caption { text-align: center; font-style: italic; color: #57534e; }
table.poetry { width: 100%; border-collapse: collapse; margin: 0.8em 0; }
table.poetry td { width: 50%; padding: 0.2em 0.6em; border: none; }
table.poetry td.sadr { text-align: right; }
table.poetry td.ajuz { text-align: left; }
table.data-table { width: 100%; border-collapse: collapse; margin: 0.8em 0; }
table.data-table td { border: 1px solid #d6d3d1; padding: 0.35em 0.5em; }
aside.footnotes { border-top: 1px solid #d6d3d1; margin-top: 1.2em; padding-top: 0.5em; font-size: 0.85em; color: #44403c; }
"#;
