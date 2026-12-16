//! Native Arabic RTL Word (`.docx` / OOXML) exporter built directly in pure Rust.
//!
//! Sets `<w:bidi/>`, `<w:rtl/>`, `<w:lang w:bidi="ar-SA"/>`, and `<w:bidiVisual/>` on all
//! Arabic paragraphs, runs, and tables so Microsoft Word and LibreOffice render diacritics,
//! headings, *matn* boxes, poetry couplets, and footnotes natively right-to-left.

use std::fmt::Write as _;
use std::fs::File;
use std::io::Write as _;
use std::path::Path;

use waraqa_ocr_core::{BlockKind, Document, SemanticRole};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::error::Result;
use crate::options::{ExportOptions, Exporter, OutputFormat, ensure_parent_dir, escape_xml};

pub struct DocxExporter;

impl Exporter for DocxExporter {
    fn format(&self) -> OutputFormat {
        OutputFormat::Docx
    }

    fn export(&self, doc: &Document, output_path: &Path, options: &ExportOptions) -> Result<()> {
        ensure_parent_dir(output_path)?;
        let file = File::create(output_path)?;
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let title = options.resolved_title(doc);
        let author = options.resolved_author(doc);

        write_zip_entry(&mut zip, "[Content_Types].xml", CONTENT_TYPES_XML, opts)?;
        write_zip_entry(&mut zip, "_rels/.rels", ROOT_RELS_XML, opts)?;
        write_zip_entry(
            &mut zip,
            "docProps/core.xml",
            &build_core_xml(&title, &author),
            opts,
        )?;
        write_zip_entry(&mut zip, "word/_rels/document.xml.rels", DOC_RELS_XML, opts)?;
        write_zip_entry(&mut zip, "word/styles.xml", STYLES_XML, opts)?;
        write_zip_entry(&mut zip, "word/settings.xml", SETTINGS_XML, opts)?;
        write_zip_entry(
            &mut zip,
            "word/document.xml",
            &build_document_xml(doc, options, &title, &author),
            opts,
        )?;

        zip.finish()?;
        Ok(())
    }
}

fn write_zip_entry(
    zip: &mut ZipWriter<File>,
    name: &str,
    content: &str,
    opts: SimpleFileOptions,
) -> Result<()> {
    zip.start_file(name, opts)?;
    zip.write_all(content.as_bytes())?;
    Ok(())
}

fn build_core_xml(title: &str, author: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:title>{}</dc:title>
  <dc:creator>{}</dc:creator>
  <dc:language>ar</dc:language>
</cp:coreProperties>"#,
        escape_xml(title),
        escape_xml(author),
    )
}

#[allow(clippy::too_many_arguments)]
fn append_rtl_paragraph(
    out: &mut String,
    text: &str,
    style_id: Option<&str>,
    jc: &str,
    size_half_pt: u16,
    bold: bool,
    color_hex: Option<&str>,
    shade_hex: Option<&str>,
    right_border_hex: Option<&str>,
) {
    // Emit each explicit newline as its own `<w:p>` rather than `<w:br/>` inside a justified
    // paragraph, preventing Word from stretching short lines across the full margin width.
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return;
    }

    for line in lines {
        let _ = writeln!(out, "    <w:p>");
        let _ = writeln!(out, "      <w:pPr>");
        if let Some(st) = style_id {
            let _ = writeln!(out, "        <w:pStyle w:val=\"{st}\"/>");
        }
        let _ = writeln!(out, "        <w:bidi/>");
        let _ = writeln!(out, "        <w:jc w:val=\"{jc}\"/>");
        if let Some(fill) = shade_hex {
            let _ = writeln!(
                out,
                "        <w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{fill}\"/>"
            );
        }
        if let Some(border) = right_border_hex {
            let _ = writeln!(
                out,
                "        <w:pBdr><w:right w:val=\"single\" w:sz=\"18\" w:space=\"8\" w:color=\"{border}\"/></w:pBdr>"
            );
        }
        let _ = writeln!(
            out,
            "        <w:spacing w:after=\"140\" w:line=\"360\" w:lineRule=\"auto\"/>"
        );
        let _ = writeln!(out, "      </w:pPr>");

        let _ = writeln!(out, "      <w:r>");
        let _ = writeln!(out, "        <w:rPr>");
        let _ = writeln!(out, "          <w:rtl/>");
        let _ = writeln!(
            out,
            "          <w:rFonts w:ascii=\"Amiri\" w:hAnsi=\"Amiri\" w:cs=\"Amiri\" w:eastAsia=\"Amiri\"/>"
        );
        if bold {
            let _ = writeln!(out, "          <w:b/><w:bCs/>");
        }
        if let Some(col) = color_hex {
            let _ = writeln!(out, "          <w:color w:val=\"{col}\"/>");
        }
        let _ = writeln!(
            out,
            "          <w:sz w:val=\"{size_half_pt}\"/><w:szCs w:val=\"{size_half_pt}\"/>"
        );
        let _ = writeln!(out, "          <w:lang w:val=\"ar-SA\" w:bidi=\"ar-SA\"/>");
        let _ = writeln!(out, "        </w:rPr>");
        let _ = writeln!(
            out,
            "        <w:t xml:space=\"preserve\">{}</w:t>",
            escape_xml(line)
        );
        let _ = writeln!(out, "      </w:r>");
        let _ = writeln!(out, "    </w:p>");
    }
}

fn append_page_break(out: &mut String) {
    let _ = writeln!(out, "    <w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
}

fn build_document_xml(
    doc: &Document,
    options: &ExportOptions,
    title: &str,
    author: &str,
) -> String {
    let mut body = String::new();

    // Title block
    append_rtl_paragraph(
        &mut body,
        title,
        Some("Title"),
        "center",
        40,
        true,
        Some("14533F"),
        None,
        None,
    );
    append_rtl_paragraph(
        &mut body,
        &format!("المؤلف: {author}"),
        None,
        "center",
        24,
        false,
        Some("6B6359"),
        None,
        None,
    );

    for (pos, page) in doc.pages.iter().enumerate() {
        if pos > 0 && options.include_page_breaks {
            append_page_break(&mut body);
        }

        if options.include_page_breaks {
            append_rtl_paragraph(
                &mut body,
                &format!("— صفحة {} —", page.page_index + 1),
                None,
                "left",
                18,
                false,
                Some("8A8175"),
                None,
                None,
            );
        }

        let mut footnotes = Vec::new();
        for block in &page.blocks {
            match &block.kind {
                BlockKind::Heading { text, .. } => {
                    if !text.trim().is_empty() {
                        append_rtl_paragraph(
                            &mut body,
                            text.trim(),
                            Some("Heading2"),
                            "right",
                            32,
                            true,
                            Some("14533F"),
                            None,
                            None,
                        );
                    }
                }
                BlockKind::Paragraph { role, text, .. } => {
                    let t = text.trim();
                    if t.is_empty() {
                        continue;
                    }
                    match role {
                        SemanticRole::Matn => append_rtl_paragraph(
                            &mut body,
                            t,
                            None,
                            "both",
                            28,
                            true,
                            None,
                            Some("F5F0E2"),
                            Some("14533F"),
                        ),
                        SemanticRole::Marginalia => append_rtl_paragraph(
                            &mut body,
                            &format!("[هامش] {t}"),
                            None,
                            "right",
                            24,
                            false,
                            Some("44403C"),
                            Some("FAF7F0"),
                            Some("B45309"),
                        ),
                        SemanticRole::Caption => append_rtl_paragraph(
                            &mut body,
                            t,
                            None,
                            "center",
                            24,
                            false,
                            Some("57534E"),
                            None,
                            None,
                        ),
                        _ => append_rtl_paragraph(
                            &mut body, t, None, "both", 28, false, None, None, None,
                        ),
                    }
                }
                BlockKind::Poetry { couplets } => {
                    // Two-column borderless RTL table (right cell = صدر, left cell = عجز)
                    let _ = writeln!(body, "    <w:tbl>");
                    let _ = writeln!(
                        body,
                        "      <w:tblPr><w:bidiVisual/><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:jc w:val=\"center\"/></w:tblPr>"
                    );
                    for c in couplets {
                        let _ = writeln!(body, "      <w:tr>");
                        for hemistich in
                            [c.right_hemistich.text.trim(), c.left_hemistich.text.trim()]
                        {
                            let _ = writeln!(
                                body,
                                "        <w:tc><w:tcPr><w:tcW w:w=\"2500\" w:type=\"pct\"/></w:tcPr>"
                            );
                            append_rtl_paragraph(
                                &mut body, hemistich, None, "center", 28, false, None, None, None,
                            );
                            let _ = writeln!(body, "        </w:tc>");
                        }
                        let _ = writeln!(body, "      </w:tr>");
                    }
                    let _ = writeln!(body, "    </w:tbl>");
                }
                BlockKind::Footnote { text, .. } => {
                    if !text.trim().is_empty() {
                        footnotes.push(text.trim().to_string());
                    }
                }
                BlockKind::Table { rows, .. } => {
                    let _ = writeln!(body, "    <w:tbl>");
                    let _ = writeln!(
                        body,
                        "      <w:tblPr><w:bidiVisual/><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblBorders><w:top w:val=\"single\" w:sz=\"4\" w:color=\"CCCCCC\"/><w:bottom w:val=\"single\" w:sz=\"4\" w:color=\"CCCCCC\"/><w:left w:val=\"single\" w:sz=\"4\" w:color=\"CCCCCC\"/><w:right w:val=\"single\" w:sz=\"4\" w:color=\"CCCCCC\"/><w:insideH w:val=\"single\" w:sz=\"4\" w:color=\"CCCCCC\"/><w:insideV w:val=\"single\" w:sz=\"4\" w:color=\"CCCCCC\"/></w:tblBorders></w:tblPr>"
                    );
                    for row in rows {
                        let _ = writeln!(body, "      <w:tr>");
                        for cell in row {
                            let _ = writeln!(body, "        <w:tc>");
                            append_rtl_paragraph(
                                &mut body,
                                cell.trim(),
                                None,
                                "right",
                                24,
                                false,
                                None,
                                None,
                                None,
                            );
                            let _ = writeln!(body, "        </w:tc>");
                        }
                        let _ = writeln!(body, "      </w:tr>");
                    }
                    let _ = writeln!(body, "    </w:tbl>");
                }
                BlockKind::Code { text, .. } => {
                    if !text.trim().is_empty() {
                        append_rtl_paragraph(
                            &mut body,
                            text.trim(),
                            None,
                            "left",
                            20,
                            false,
                            Some("1F2937"),
                            Some("F3F4F6"),
                            None,
                        );
                    }
                }
                BlockKind::HeaderFooter { text, .. } => {
                    if options.include_headers_footers && !text.trim().is_empty() {
                        append_rtl_paragraph(
                            &mut body,
                            text.trim(),
                            None,
                            "center",
                            20,
                            false,
                            Some("78716C"),
                            None,
                            None,
                        );
                    }
                }
            }
        }

        if !footnotes.is_empty() {
            append_rtl_paragraph(
                &mut body,
                "______________________________",
                None,
                "right",
                20,
                false,
                Some("A8A29E"),
                None,
                None,
            );
            for f in footnotes {
                append_rtl_paragraph(
                    &mut body,
                    &f,
                    None,
                    "right",
                    22,
                    false,
                    Some("44403C"),
                    None,
                    None,
                );
            }
        }
    }

    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
{body}
    <w:sectPr>
      <w:bidi/>
      <w:pgSz w:w="11906" w:h="16838"/>
      <w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>
    </w:sectPr>
  </w:body>
</w:document>"#
    )
}

const CONTENT_TYPES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>
  <Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
</Types>"#;

const ROOT_RELS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>
</Relationships>"#;

const DOC_RELS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>
</Relationships>"#;

const STYLES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault>
      <w:rPr>
        <w:rFonts w:ascii="Amiri" w:hAnsi="Amiri" w:cs="Amiri" w:eastAsia="Amiri"/>
        <w:sz w:val="28"/><w:szCs w:val="28"/>
        <w:lang w:val="ar-SA" w:bidi="ar-SA"/>
      </w:rPr>
    </w:rPrDefault>
    <w:pPrDefault>
      <w:pPr><w:bidi/></w:pPr>
    </w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal"/>
    <w:pPr><w:bidi/></w:pPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Title">
    <w:name w:val="Title"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:bidi/><w:jc w:val="center"/></w:pPr>
    <w:rPr><w:b/><w:bCs/><w:sz w:val="40"/><w:szCs w:val="40"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading2">
    <w:name w:val="heading 2"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:bidi/><w:keepNext/><w:outlineLvl w:val="1"/></w:pPr>
    <w:rPr><w:b/><w:bCs/><w:color w:val="14533F"/><w:sz w:val="32"/><w:szCs w:val="32"/></w:rPr>
  </w:style>
</w:styles>"#;

const SETTINGS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:compat>
    <w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/>
  </w:compat>
  <w:themeFontLang w:val="ar-SA" w:bidi="ar-SA"/>
</w:settings>"#;
