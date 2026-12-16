//! Multi-format Arabic RTL document exporters for Waraqa:
//! `TXT`, `Markdown`, `HTML`, `Word (.docx)`, `EPUB 3 (.epub)`, `Searchable PDF (.pdf)`,
//! `JSON`, and `JSONL`.

pub mod docx;
pub mod epub;
pub mod error;
pub mod html;
pub mod json;
pub mod markdown;
pub mod options;
pub mod searchable_pdf;
pub mod txt;

use std::path::Path;

use waraqa_ocr_core::Document;

pub use docx::DocxExporter;
pub use epub::EpubExporter;
pub use error::{ExportError, Result};
pub use html::HtmlExporter;
pub use json::{JsonExporter, JsonlExporter};
pub use markdown::MarkdownExporter;
pub use options::{ExportOptions, ExportedFile, Exporter, OutputFormat};
pub use searchable_pdf::SearchablePdfExporter;
pub use txt::TxtExporter;

/// Returns all 8 supported output formats.
pub fn supported_formats() -> &'static [OutputFormat] {
    &[
        OutputFormat::PlainText,
        OutputFormat::Markdown,
        OutputFormat::Html,
        OutputFormat::Docx,
        OutputFormat::Epub,
        OutputFormat::SearchablePdf,
        OutputFormat::Json,
        OutputFormat::Jsonl,
    ]
}

/// Export a unified [`Document`] AST to a single target format at `output_path`.
pub fn export_document(
    doc: &Document,
    format: OutputFormat,
    output_path: &Path,
    options: &ExportOptions,
) -> Result<ExportedFile> {
    match format {
        OutputFormat::PlainText => TxtExporter.export(doc, output_path, options)?,
        OutputFormat::Markdown => MarkdownExporter.export(doc, output_path, options)?,
        OutputFormat::Html => HtmlExporter.export(doc, output_path, options)?,
        OutputFormat::Docx => DocxExporter.export(doc, output_path, options)?,
        OutputFormat::Epub => EpubExporter.export(doc, output_path, options)?,
        OutputFormat::SearchablePdf => SearchablePdfExporter.export(doc, output_path, options)?,
        OutputFormat::Json => JsonExporter.export(doc, output_path, options)?,
        OutputFormat::Jsonl => JsonlExporter.export(doc, output_path, options)?,
    }

    let size_bytes = std::fs::metadata(output_path)?.len();
    Ok(ExportedFile {
        format,
        path: output_path.to_path_buf(),
        size_bytes,
    })
}

/// Export a [`Document`] to multiple formats inside `output_dir` using `base_name` as filename stem.
///
/// For example, `base_name = "kitab"` with `[Markdown, Docx, Epub, SearchablePdf]` writes:
/// `kitab.md`, `kitab.docx`, `kitab.epub`, `kitab.searchable.pdf`.
pub fn export_many(
    doc: &Document,
    formats: &[OutputFormat],
    output_dir: &Path,
    base_name: &str,
    options: &ExportOptions,
) -> Result<Vec<ExportedFile>> {
    std::fs::create_dir_all(output_dir)?;
    let safe_stem = if base_name.trim().is_empty() {
        "waraqa-book"
    } else {
        base_name.trim()
    };

    let mut results = Vec::with_capacity(formats.len());
    for &fmt in formats {
        let filename = match fmt {
            OutputFormat::SearchablePdf => format!("{safe_stem}.searchable.pdf"),
            other => format!("{safe_stem}.{}", other.extension()),
        };
        let dest = output_dir.join(filename);
        results.push(export_document(doc, fmt, &dest, options)?);
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use super::*;
    use waraqa_ocr_core::{
        AnnotatedLine, BlockKind, BoundingBox, LayoutBlock, PipelineMode, PoetryCouplet,
        RecognizedLine, SemanticRole, StructuredPage,
    };

    fn mk_line(x1: f32, y1: f32, x2: f32, y2: f32, text: &str) -> RecognizedLine {
        RecognizedLine {
            bounds: BoundingBox { x1, y1, x2, y2 },
            text: text.to_string(),
            visual: text.to_string(),
            confidence: 0.98,
        }
    }

    fn sample_turath_document() -> Document {
        let heading_line = mk_line(300.0, 60.0, 700.0, 100.0, "باب المياه والطهارة");
        let matn_line = mk_line(
            100.0,
            150.0,
            900.0,
            190.0,
            "المتن: المياهُ التي يجوزُ التطهيرُ بها سبعُ مياهٍ.",
        );
        let sharh_line = mk_line(
            100.0,
            220.0,
            900.0,
            260.0,
            "الشرح: أيْ يصحُّ رفعُ الحدثِ وإزالةُ النجسِ بها.",
        );
        let sadr = mk_line(520.0, 320.0, 880.0, 355.0, "قِفا نَبكِ مِن ذِكرى حَبيبٍ وَمَنزِلِ");
        let ajuz = mk_line(120.0, 322.0, 480.0, 357.0, "بِسِقطِ اللِوى بَينَ الدَخولِ فَحَومَلِ");
        let footnote_line = mk_line(
            100.0,
            920.0,
            900.0,
            955.0,
            "(1) أخرجه البخاري في كتاب الوضوء.",
        );

        let page = StructuredPage {
            page_index: 0,
            width: 1000,
            height: 1400,
            rotation: 0,
            elapsed_ms: 250,
            layout_mode: PipelineMode::FullBook,
            regions: Vec::new(),
            lines: vec![
                AnnotatedLine {
                    line: heading_line.clone(),
                    role: SemanticRole::Heading,
                },
                AnnotatedLine {
                    line: matn_line.clone(),
                    role: SemanticRole::Matn,
                },
                AnnotatedLine {
                    line: sharh_line.clone(),
                    role: SemanticRole::Sharh,
                },
                AnnotatedLine {
                    line: sadr.clone(),
                    role: SemanticRole::Poetry,
                },
                AnnotatedLine {
                    line: ajuz.clone(),
                    role: SemanticRole::Poetry,
                },
                AnnotatedLine {
                    line: footnote_line.clone(),
                    role: SemanticRole::Footnote,
                },
            ],
            blocks: vec![
                LayoutBlock {
                    kind: BlockKind::Heading {
                        level: 2,
                        text: heading_line.text.clone(),
                        lines: vec![heading_line.clone()],
                    },
                    bounds: heading_line.bounds,
                },
                LayoutBlock {
                    kind: BlockKind::Paragraph {
                        role: SemanticRole::Matn,
                        text: matn_line.text.clone(),
                        lines: vec![matn_line.clone()],
                    },
                    bounds: matn_line.bounds,
                },
                LayoutBlock {
                    kind: BlockKind::Paragraph {
                        role: SemanticRole::Sharh,
                        text: sharh_line.text.clone(),
                        lines: vec![sharh_line.clone()],
                    },
                    bounds: sharh_line.bounds,
                },
                LayoutBlock {
                    kind: BlockKind::Poetry {
                        couplets: vec![PoetryCouplet {
                            right_hemistich: sadr.clone(),
                            left_hemistich: ajuz.clone(),
                        }],
                    },
                    bounds: BoundingBox {
                        x1: 120.0,
                        y1: 320.0,
                        x2: 880.0,
                        y2: 357.0,
                    },
                },
                LayoutBlock {
                    kind: BlockKind::Footnote {
                        text: footnote_line.text.clone(),
                        lines: vec![footnote_line.clone()],
                    },
                    bounds: footnote_line.bounds,
                },
            ],
        };

        Document {
            title: Some("كتاب الطهارة التجريبي".to_string()),
            author: Some("المؤلف التجريبي".to_string()),
            source_path: None,
            pages: vec![page],
            total_elapsed_ms: 250,
        }
    }

    #[test]
    fn exports_all_eight_formats_with_valid_arabic_rtl_structure() {
        let dir = tempfile::tempdir().unwrap();
        let doc = sample_turath_document();
        let opts = ExportOptions::default();

        let exported = export_many(&doc, supported_formats(), dir.path(), "turath", &opts).unwrap();
        assert_eq!(exported.len(), 8);
        for f in &exported {
            assert!(f.path.is_file(), "missing exported file {:?}", f.path);
            assert!(f.size_bytes > 0, "empty exported file {:?}", f.path);
        }

        // Verify TXT & Markdown preserve Arabic tashkeel & poetry
        let txt = std::fs::read_to_string(dir.path().join("turath.txt")).unwrap();
        assert!(txt.contains("باب المياه والطهارة"));
        assert!(txt.contains("المياهُ التي يجوزُ"));
        assert!(txt.contains("***"));

        let md = std::fs::read_to_string(dir.path().join("turath.md")).unwrap();
        assert!(md.contains("## باب المياه والطهارة"));
        assert!(md.contains("| الصدر | العجز |"));
        assert!(md.contains("**الحواشي:**"));

        // Verify HTML has RTL direction & TOC link
        let html = std::fs::read_to_string(dir.path().join("turath.html")).unwrap();
        assert!(html.contains("lang=\"ar\" dir=\"rtl\""));
        assert!(html.contains("فهرس المحتويات"));
        assert!(html.contains("block-matn"));

        // Verify DOCX ZIP contains native RTL bidi markers & Arabic content
        {
            let docx_file = std::fs::File::open(dir.path().join("turath.docx")).unwrap();
            let mut archive = zip::ZipArchive::new(docx_file).unwrap();
            let mut doc_xml = String::new();
            archive
                .by_name("word/document.xml")
                .unwrap()
                .read_to_string(&mut doc_xml)
                .unwrap();
            assert!(doc_xml.contains("<w:bidi/>"));
            assert!(doc_xml.contains("<w:rtl/>"));
            assert!(doc_xml.contains("<w:bidiVisual/>"));
            assert!(doc_xml.contains("باب المياه والطهارة"));
            assert!(
                !doc_xml.contains("<w:br/>"),
                "soft <w:br/> causes Word justified line stretching"
            );

            let mut settings_xml = String::new();
            archive
                .by_name("word/settings.xml")
                .unwrap()
                .read_to_string(&mut settings_xml)
                .unwrap();
            assert!(settings_xml.contains("compatibilityMode"));
        }

        // Verify EPUB 3 ZIP has uncompressed mimetype first & RTL page progression
        {
            let epub_file = std::fs::File::open(dir.path().join("turath.epub")).unwrap();
            let mut archive = zip::ZipArchive::new(epub_file).unwrap();
            let mime = archive.by_index(0).unwrap();
            assert_eq!(mime.name().unwrap(), "mimetype");
            assert_eq!(mime.compression(), zip::CompressionMethod::Stored);
            drop(mime);

            let mut opf = String::new();
            archive
                .by_name("OEBPS/content.opf")
                .unwrap()
                .read_to_string(&mut opf)
                .unwrap();
            assert!(opf.contains("page-progression-direction=\"rtl\""));
            assert!(opf.contains("<dc:language>ar</dc:language>"));

            let mut nav = String::new();
            archive
                .by_name("OEBPS/nav.xhtml")
                .unwrap()
                .read_to_string(&mut nav)
                .unwrap();
            assert!(nav.contains("باب المياه والطهارة"));
        }

        // Verify JSON & JSONL deserialize cleanly
        let json_str = std::fs::read_to_string(dir.path().join("turath.json")).unwrap();
        let roundtrip: Document = serde_json::from_str(&json_str).unwrap();
        assert_eq!(roundtrip.pages.len(), 1);

        let jsonl_str = std::fs::read_to_string(dir.path().join("turath.jsonl")).unwrap();
        assert_eq!(jsonl_str.lines().count(), 1);

        // Verify Searchable PDF has valid PDF header + GlyphLess Unicode font + EOF
        let pdf_bytes = std::fs::read(dir.path().join("turath.searchable.pdf")).unwrap();
        assert!(pdf_bytes.starts_with(b"%PDF-"));
        assert!(pdf_bytes.windows(5).any(|w| w == b"%%EOF"));
        let pdf_ascii = String::from_utf8_lossy(&pdf_bytes);
        assert!(pdf_ascii.contains("GlyphLessFont"));
        assert!(pdf_ascii.contains("Identity-H"));

        // Real PDFium extraction check (same engine as Chrome & Edge) when pdfium is available:
        if let Ok(extracted) = waraqa_pdf_engine::with_pdfium(None, |pdfium| {
            let pdf_doc = pdfium
                .load_pdf_from_file(&dir.path().join("turath.searchable.pdf"), None)
                .map_err(|e| waraqa_pdf_engine::PdfError::Pdfium(e.to_string()))?;
            let page = pdf_doc
                .pages()
                .get(0)
                .map_err(|e| waraqa_pdf_engine::PdfError::Pdfium(e.to_string()))?;
            let text = page
                .text()
                .map_err(|e| waraqa_pdf_engine::PdfError::Pdfium(e.to_string()))?
                .all();
            Ok(text)
        }) {
            println!("=== PDFium extracted Arabic text ===\n{extracted}");
            assert!(
                extracted.contains("باب المياه والطهارة"),
                "PDFium extracted reversed/corrupt Arabic text: {extracted:?}"
            );
            assert!(
                extracted.contains("المياهُ التي يجوزُ"),
                "PDFium failed to preserve diacritics in extracted text: {extracted:?}"
            );
        }
    }

    #[test]
    fn exports_50_page_book_with_xml_special_chars_and_verifies_pdfium_bounds() {
        let dir = tempfile::tempdir().unwrap();
        let mut pages = Vec::with_capacity(50);
        for p in 0..50usize {
            let line_txt = format!("صفحة {} — <اختبار & \"توثيق\"> نص عربي مشكَّل", p + 1);
            let line = mk_line(100.0, 120.0, 900.0, 160.0, &line_txt);
            pages.push(StructuredPage {
                page_index: p,
                width: 1000,
                height: 1400,
                rotation: 0,
                elapsed_ms: 50,
                layout_mode: PipelineMode::FullBook,
                regions: Vec::new(),
                lines: vec![AnnotatedLine {
                    line: line.clone(),
                    role: SemanticRole::Body,
                }],
                blocks: vec![LayoutBlock {
                    kind: BlockKind::Paragraph {
                        role: SemanticRole::Body,
                        text: line.text.clone(),
                        lines: vec![line.clone()],
                    },
                    bounds: line.bounds,
                }],
            });
        }

        let doc = Document {
            title: Some("كتاب <التحقيق & المراجعة>".into()),
            author: Some("الباحث".into()),
            source_path: None,
            pages,
            total_elapsed_ms: 2500,
        };

        let exported = export_many(
            &doc,
            supported_formats(),
            dir.path(),
            "book50",
            &ExportOptions::default(),
        )
        .unwrap();
        assert_eq!(exported.len(), 8);

        // JSONL has exact 50 lines
        let jsonl = std::fs::read_to_string(dir.path().join("book50.jsonl")).unwrap();
        assert_eq!(jsonl.lines().count(), 50);

        // HTML properly escapes XML special characters
        let html = std::fs::read_to_string(dir.path().join("book50.html")).unwrap();
        assert!(html.contains("&lt;اختبار &amp; &quot;توثيق&quot;&gt;"));

        // DOCX properly escapes XML special characters
        {
            let docx_file = std::fs::File::open(dir.path().join("book50.docx")).unwrap();
            let mut archive = zip::ZipArchive::new(docx_file).unwrap();
            let mut doc_xml = String::new();
            archive
                .by_name("word/document.xml")
                .unwrap()
                .read_to_string(&mut doc_xml)
                .unwrap();
            assert!(doc_xml.contains("&lt;اختبار &amp; &quot;توثيق&quot;&gt;"));
        }

        // EPUB has all 50 page XHTML files
        {
            let epub_file = std::fs::File::open(dir.path().join("book50.epub")).unwrap();
            let mut archive = zip::ZipArchive::new(epub_file).unwrap();
            assert!(archive.by_name("OEBPS/page_0001.xhtml").is_ok());
            assert!(archive.by_name("OEBPS/page_0050.xhtml").is_ok());
        }

        // PDFium verifies all 50 pages and extracts un-reversed Arabic from first and last page
        if let Ok((count, first_txt, last_txt)) = waraqa_pdf_engine::with_pdfium(None, |pdfium| {
            let pdf_doc = pdfium
                .load_pdf_from_file(&dir.path().join("book50.searchable.pdf"), None)
                .map_err(|e| waraqa_pdf_engine::PdfError::Pdfium(e.to_string()))?;
            let count = pdf_doc.pages().len() as usize;
            let p0 = pdf_doc
                .pages()
                .get(0)
                .map_err(|e| waraqa_pdf_engine::PdfError::Pdfium(e.to_string()))?;
            let first_txt = p0
                .text()
                .map_err(|e| waraqa_pdf_engine::PdfError::Pdfium(e.to_string()))?
                .all();
            let p49 = pdf_doc
                .pages()
                .get(49)
                .map_err(|e| waraqa_pdf_engine::PdfError::Pdfium(e.to_string()))?;
            let last_txt = p49
                .text()
                .map_err(|e| waraqa_pdf_engine::PdfError::Pdfium(e.to_string()))?
                .all();
            Ok((count, first_txt, last_txt))
        }) {
            assert_eq!(count, 50);
            assert!(
                first_txt.contains("<اختبار & \"توثيق\">") && first_txt.contains("نص عربي"),
                "page 1 text: {first_txt:?}"
            );
            assert!(last_txt.contains("صفحة 50"), "page 50 text: {last_txt:?}");
        }
    }
}
