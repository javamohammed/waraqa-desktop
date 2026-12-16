//! Searchable PDF exporter (`.pdf`): embeds original scanned page images with an aligned,
//! invisible Unicode Arabic text layer (`3 Tr` + GlyphLess Type0/CIDFontType2 + `/ToUnicode` CMap).
//!
//! Zero external fonts or native tools required — works identically on Windows and Linux and
//! supports full Arabic Unicode, diacritics (*tashkeel*), and classical glyphs in PDF viewers.

use std::io::{Cursor, Write as _};
use std::path::Path;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::DynamicImage;
use image::codecs::jpeg::JpegEncoder;
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, TextRenderingMode};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use unicode_bidi::{BidiInfo, Level};
use waraqa_ocr_core::{Document, StructuredPage};
use waraqa_pdf_engine::{PdfRenderConfig, SpreadSplitMode, with_pdfium};

use crate::error::Result;
use crate::options::{ExportOptions, Exporter, OutputFormat, ensure_parent_dir};

pub struct SearchablePdfExporter;

impl Exporter for SearchablePdfExporter {
    fn format(&self) -> OutputFormat {
        OutputFormat::SearchablePdf
    }

    fn export(&self, doc: &Document, output_path: &Path, options: &ExportOptions) -> Result<()> {
        ensure_parent_dir(output_path)?;
        let bytes = build_searchable_pdf_bytes(doc, options)?;
        std::fs::write(output_path, bytes)?;
        Ok(())
    }
}

/// Build the complete Searchable PDF binary in memory.
pub fn build_searchable_pdf_bytes(doc: &Document, options: &ExportOptions) -> Result<Vec<u8>> {
    let mut pdf = Pdf::new();
    let mut alloc = Ref::new(1);

    let catalog_id = alloc.bump();
    let pages_id = alloc.bump();
    let font_id = alloc.bump();
    let cid_font_id = alloc.bump();
    let font_desc_id = alloc.bump();
    let font_stream_id = alloc.bump();
    let cid_to_gid_id = alloc.bump();
    let to_unicode_id = alloc.bump();
    let info_id = alloc.bump();

    // Document info dictionary.
    let title = options.resolved_title(doc);
    let author = options.resolved_author(doc);
    {
        let mut info = pdf.document_info(info_id);
        info.title(TextStr(&title));
        info.author(TextStr(&author));
        info.creator(TextStr("Waraqa Desktop OCR"));
    }

    // Shared GlyphLess Unicode Type0 font (embedded once for the entire book!).
    write_glyphless_unicode_font(
        &mut pdf,
        font_id,
        cid_font_id,
        font_desc_id,
        font_stream_id,
        cid_to_gid_id,
        to_unicode_id,
    )?;

    let mut page_ids = Vec::with_capacity(doc.pages.len());

    // Stream each scanned source page directly into the PDF inside a single PDFium session
    // (O(1) per-page image memory even on 1000-page books, zero per-page PDF re-opening).
    let quality = options.searchable_pdf_jpeg_quality.clamp(50, 95);
    let source_is_pdf = doc
        .source_path
        .as_deref()
        .filter(|p| p.is_file())
        .and_then(|p| p.extension().and_then(|e| e.to_str()))
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));

    let mut append_page =
        |page: &StructuredPage, image_obj: Option<(Vec<u8>, u32, u32)>| -> Result<()> {
            let page_id = alloc.bump();
            let content_id = alloc.bump();

            let px_w = page.width.max(1) as f32;
            let px_h = page.height.max(1) as f32;
            let ref_dpi = f32::from(options.searchable_pdf_dpi.clamp(72, 300));
            let page_w_pt = (px_w * 72.0 / ref_dpi).max(72.0);
            let page_h_pt = (px_h * 72.0 / ref_dpi).max(72.0);

            let image_id = if let Some((jpg_bytes, img_w, img_h)) = image_obj {
                let id = alloc.bump();
                let mut img = pdf.image_xobject(id, &jpg_bytes);
                img.filter(Filter::DctDecode);
                img.width(img_w as i32);
                img.height(img_h as i32);
                img.color_space().device_rgb();
                img.bits_per_component(8);
                img.finish();
                Some(id)
            } else {
                None
            };

            let mut content = Content::new();
            if image_id.is_some() {
                content.save_state();
                content.transform([page_w_pt, 0.0, 0.0, page_h_pt, 0.0, 0.0]);
                content.x_object(Name(b"Im0"));
                content.restore_state();
            }

            let scale_x = page_w_pt / px_w;
            let scale_y = page_h_pt / px_h;

            content.begin_text();
            content.set_text_rendering_mode(TextRenderingMode::Invisible);

            for annotated in &page.lines {
                let visual_owned: String;
                let raw_visual = annotated.line.visual.trim();
                let text_to_emit: &str = if !raw_visual.is_empty()
                    && (raw_visual != annotated.line.text.trim()
                        || !contains_rtl_char(annotated.line.text.trim()))
                {
                    raw_visual
                } else {
                    let logical = annotated.line.text.trim();
                    if logical.is_empty() {
                        continue;
                    }
                    visual_owned = logical_to_pdf_visual(logical);
                    &visual_owned
                };
                if text_to_emit.is_empty() {
                    continue;
                }
                let text_clean: std::borrow::Cow<'_, str> =
                    if let Some(prefix) = text_to_emit.strip_suffix('-') {
                        std::borrow::Cow::Owned(format!("{prefix}\u{2010}"))
                    } else {
                        std::borrow::Cow::Borrowed(text_to_emit)
                    };

                let b = annotated.line.bounds;
                let pdf_x = (b.x1 * scale_x).clamp(0.0, page_w_pt);
                let pdf_y_bottom = (page_h_pt - b.y2 * scale_y).clamp(0.0, page_h_pt);
                let box_w = ((b.x2 - b.x1) * scale_x).max(4.0);
                let box_h = ((b.y2 - b.y1) * scale_y).max(6.0);

                let utf16_units: Vec<u16> = text_clean.encode_utf16().collect();
                if utf16_units.is_empty() {
                    continue;
                }
                let mut raw_bytes = Vec::with_capacity(utf16_units.len() * 2);
                for unit in &utf16_units {
                    raw_bytes.extend_from_slice(&unit.to_be_bytes());
                }

                let natural_w = (utf16_units.len() as f32) * 0.5 * box_h;
                let horiz_scale_pct = if natural_w > 0.01 {
                    ((box_w / natural_w) * 100.0).clamp(10.0, 400.0)
                } else {
                    100.0
                };

                content.set_font(Name(b"F0"), box_h);
                content.set_horizontal_scaling(horiz_scale_pct);
                let baseline_y = pdf_y_bottom + box_h * 0.15;
                content.set_text_matrix([1.0, 0.0, 0.0, 1.0, pdf_x, baseline_y]);
                content.show(Str(&raw_bytes));
            }
            content.end_text();

            let compressed_stream = zlib_compress(&content.finish())?;
            pdf.stream(content_id, &compressed_stream)
                .filter(Filter::FlateDecode);

            let mut page_obj = pdf.page(page_id);
            page_obj.parent(pages_id);
            page_obj.media_box(Rect::new(0.0, 0.0, page_w_pt, page_h_pt));
            page_obj.contents(content_id);
            let mut resources = page_obj.resources();
            resources.fonts().pair(Name(b"F0"), font_id);
            if let Some(im_id) = image_id {
                resources.x_objects().pair(Name(b"Im0"), im_id);
            }
            resources.finish();
            page_obj.finish();

            page_ids.push(page_id);
            Ok(())
        };

    if source_is_pdf && let Some(src) = doc.source_path.as_deref() {
        let render_cfg = PdfRenderConfig {
            dpi: options.searchable_pdf_dpi.clamp(72, 300),
            split_spreads: SpreadSplitMode::Off,
            max_edge_px: Some(3000),
        };
        let scale = f32::from(render_cfg.dpi) / 72.0;

        with_pdfium(options.pdfium_path.as_deref(), |pdfium| {
            let pdf_doc = pdfium
                .load_pdf_from_file(src, None)
                .map_err(|e| waraqa_pdf_engine::PdfError::Pdfium(e.to_string()))?;
            let total = pdf_doc.pages().len() as usize;

            for page in &doc.pages {
                let image_obj = if page.page_index < total {
                    let pdf_page = pdf_doc
                        .pages()
                        .get(page.page_index as i32)
                        .map_err(|e| waraqa_pdf_engine::PdfError::Pdfium(e.to_string()))?;
                    let mut target_w = (pdf_page.width().value * scale).round().max(1.0);
                    let mut target_h = (pdf_page.height().value * scale).round().max(1.0);
                    if let Some(max_edge) = render_cfg.max_edge_px {
                        let max_f = max_edge as f32;
                        let longest = target_w.max(target_h);
                        if longest > max_f {
                            let ratio = max_f / longest;
                            target_w = (target_w * ratio).round().max(1.0);
                            target_h = (target_h * ratio).round().max(1.0);
                        }
                    }
                    let p_cfg = pdfium_render::prelude::PdfRenderConfig::new()
                        .set_target_width(target_w as i32)
                        .set_target_height(target_h as i32);
                    let img = pdf_page
                        .render_with_config(&p_cfg)
                        .and_then(|b| b.as_image())
                        .map_err(|e| waraqa_pdf_engine::PdfError::Pdfium(e.to_string()))?;
                    encode_oriented_jpeg(img, page.rotation, quality).ok()
                } else {
                    None
                };

                append_page(page, image_obj)
                    .map_err(|e| waraqa_pdf_engine::PdfError::Pdfium(e.to_string()))?;
            }
            Ok(())
        })?;
    } else {
        for (idx, page) in doc.pages.iter().enumerate() {
            let image_obj = if idx == 0
                && let Some(src) = doc.source_path.as_deref().filter(|p| p.is_file())
            {
                let img = image::open(src)?;
                Some(encode_oriented_jpeg(img, page.rotation, quality)?)
            } else {
                None
            };
            append_page(page, image_obj)?;
        }
    }

    pdf.pages(pages_id)
        .kids(page_ids.iter().copied())
        .count(page_ids.len() as i32);

    let mut catalog = pdf.catalog(catalog_id);
    catalog.pages(pages_id);
    catalog.finish();

    Ok(pdf.finish())
}

fn encode_oriented_jpeg(
    img: DynamicImage,
    rotation: u16,
    quality: u8,
) -> Result<(Vec<u8>, u32, u32)> {
    let oriented = match rotation {
        90 => img.rotate270(),
        270 => img.rotate90(),
        180 => img.rotate180(),
        _ => img,
    };
    let rgb = oriented.to_rgb8();
    let (w, h) = (rgb.width(), rgb.height());
    let mut jpg_bytes = Vec::new();
    let mut cursor = Cursor::new(&mut jpg_bytes);
    let mut encoder = JpegEncoder::new_with_quality(&mut cursor, quality);
    encoder.encode(&rgb, w, h, image::ExtendedColorType::Rgb8)?;
    Ok((jpg_bytes, w, h))
}

fn zlib_compress(data: &[u8]) -> Result<Vec<u8>> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(data)?;
    Ok(enc.finish()?)
}

fn write_glyphless_unicode_font(
    pdf: &mut Pdf,
    font_id: Ref,
    cid_font_id: Ref,
    font_desc_id: Ref,
    font_stream_id: Ref,
    cid_to_gid_id: Ref,
    to_unicode_id: Ref,
) -> Result<()> {
    let ttf_bytes = build_minimal_glyphless_ttf();
    let compressed_ttf = zlib_compress(&ttf_bytes)?;
    pdf.stream(font_stream_id, &compressed_ttf)
        .filter(Filter::FlateDecode)
        .pair(Name(b"Length1"), ttf_bytes.len() as i32);

    // Map CID 0 -> GID 0, CID 1..=65535 -> GID 1 (500-unit advance).
    let mut cid_to_gid = Vec::with_capacity(65536 * 2);
    cid_to_gid.extend_from_slice(&[0u8, 0u8]);
    for _ in 1..=65535u32 {
        cid_to_gid.extend_from_slice(&[0u8, 1u8]);
    }
    let compressed_cid_to_gid = zlib_compress(&cid_to_gid)?;
    pdf.stream(cid_to_gid_id, &compressed_cid_to_gid)
        .filter(Filter::FlateDecode);

    // Identity ToUnicode CMap covering all BMP codepoints (<0000>..<FFFF>).
    let to_unicode_raw = b"/CIDInit /ProcSet findresource begin\n\
12 dict begin\n\
begincmap\n\
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
/CMapName /Adobe-Identity-UCS def\n\
/CMapType 2 def\n\
1 begincodespacerange\n\
<0000> <FFFF>\n\
endcodespacerange\n\
1 beginbfrange\n\
<0000> <FFFF> <0000>\n\
endbfrange\n\
endcmap\n\
CMapName currentdict /CMap defineresource pop\n\
end\n\
end\n";
    let compressed_cmap = zlib_compress(to_unicode_raw)?;
    pdf.stream(to_unicode_id, &compressed_cmap)
        .filter(Filter::FlateDecode);

    let mut desc = pdf.font_descriptor(font_desc_id);
    desc.name(Name(b"GlyphLessFont"));
    desc.flags(FontFlags::SYMBOLIC);
    desc.bbox(Rect::new(0.0, -200.0, 500.0, 800.0));
    desc.italic_angle(0.0);
    desc.ascent(800.0);
    desc.descent(-200.0);
    desc.cap_height(800.0);
    desc.stem_v(80.0);
    desc.font_file2(font_stream_id);
    desc.finish();

    let mut cid = pdf.cid_font(cid_font_id);
    cid.subtype(CidFontType::Type2);
    cid.base_font(Name(b"GlyphLessFont"));
    cid.system_info(SystemInfo {
        registry: Str(b"Adobe"),
        ordering: Str(b"Identity"),
        supplement: 0,
    });
    cid.font_descriptor(font_desc_id);
    cid.default_width(500.0);
    cid.cid_to_gid_map_stream(cid_to_gid_id);
    cid.finish();

    let mut type0 = pdf.type0_font(font_id);
    type0.base_font(Name(b"GlyphLessFont"));
    type0.encoding_predefined(Name(b"Identity-H"));
    type0.descendant_font(cid_font_id);
    type0.to_unicode(to_unicode_id);
    type0.finish();

    Ok(())
}

/// Build a valid, minimal ~380-byte TrueType font (GID 0 = empty `.notdef`, GID 1 = 500x800 box)
/// with accurate OpenType table directory & `head.checkSumAdjustment`.
fn build_minimal_glyphless_ttf() -> Vec<u8> {
    // `glyf`: GID 0 empty, GID 1 = simple 4-point contour box (0,0)-(500,800)
    let mut glyf = Vec::new();
    for v in [1i16, 0, 0, 500, 800] {
        glyf.extend_from_slice(&v.to_be_bytes());
    }
    glyf.extend_from_slice(&3u16.to_be_bytes()); // endPtsOfContours[0] = 3
    glyf.extend_from_slice(&0u16.to_be_bytes()); // instructionLength = 0
    glyf.extend_from_slice(&[0x31u8, 0x21, 0x11, 0x21]); // flags
    for v in [500i16, -500, 800] {
        glyf.extend_from_slice(&v.to_be_bytes());
    }
    while glyf.len() % 4 != 0 {
        glyf.push(0);
    }

    // `loca` (short format: offsets / 2)
    let mut loca = Vec::new();
    loca.extend_from_slice(&0u16.to_be_bytes());
    loca.extend_from_slice(&0u16.to_be_bytes());
    loca.extend_from_slice(&((glyf.len() / 2) as u16).to_be_bytes());

    // `head` (54 bytes)
    let mut head = Vec::with_capacity(54);
    head.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // version 1.0
    head.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // fontRevision 1.0
    head.extend_from_slice(&0u32.to_be_bytes()); // checkSumAdjustment (patched at end)
    head.extend_from_slice(&0x5F0F_3CF5u32.to_be_bytes()); // magicNumber
    head.extend_from_slice(&0x000Bu16.to_be_bytes()); // flags
    head.extend_from_slice(&1000u16.to_be_bytes()); // unitsPerEm
    head.extend_from_slice(&0i64.to_be_bytes()); // created
    head.extend_from_slice(&0i64.to_be_bytes()); // modified
    for v in [0i16, -200, 500, 800] {
        head.extend_from_slice(&v.to_be_bytes());
    }
    head.extend_from_slice(&0u16.to_be_bytes()); // macStyle
    head.extend_from_slice(&8u16.to_be_bytes()); // lowestRecPPEM
    head.extend_from_slice(&2i16.to_be_bytes()); // fontDirectionHint
    head.extend_from_slice(&0i16.to_be_bytes()); // indexToLocFormat (short)
    head.extend_from_slice(&0i16.to_be_bytes()); // glyphDataFormat

    // `hhea` (36 bytes)
    let mut hhea = Vec::with_capacity(36);
    hhea.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    for v in [800i16, -200, 0] {
        hhea.extend_from_slice(&v.to_be_bytes());
    }
    hhea.extend_from_slice(&500u16.to_be_bytes()); // advanceWidthMax
    for v in [0i16, 0, 500, 1, 0, 0, 0, 0, 0, 0, 0] {
        hhea.extend_from_slice(&v.to_be_bytes());
    }
    hhea.extend_from_slice(&2u16.to_be_bytes()); // numberOfHMetrics

    // `hmtx` (2 glyphs x 4 bytes)
    let mut hmtx = Vec::with_capacity(8);
    for _ in 0..2 {
        hmtx.extend_from_slice(&500u16.to_be_bytes());
        hmtx.extend_from_slice(&0i16.to_be_bytes());
    }

    // `maxp` (32 bytes, version 1.0)
    let mut maxp = Vec::with_capacity(32);
    maxp.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    for v in [2u16, 4, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0] {
        maxp.extend_from_slice(&v.to_be_bytes());
    }

    // `cmap` (format 4 subtable mapping U+0020 -> GID 1 + 0xFFFF sentinel)
    let mut cmap_sub = Vec::with_capacity(32);
    for v in [
        4u16, 32, 0, 4, 4, 1, 0, // header
        0x0020, 0xFFFF, // endCode
        0,      // reservedPad
        0x0020, 0xFFFF, // startCode
        0xFFE1, 1, // idDelta (-31 mod 65536 = 0xFFE1 -> 0x20 + (-31) = 1)
        0, 0, // idRangeOffset
    ] {
        cmap_sub.extend_from_slice(&v.to_be_bytes());
    }
    let mut cmap = Vec::with_capacity(12 + cmap_sub.len());
    cmap.extend_from_slice(&0u16.to_be_bytes()); // version
    cmap.extend_from_slice(&1u16.to_be_bytes()); // numTables
    cmap.extend_from_slice(&3u16.to_be_bytes()); // platformID (Windows)
    cmap.extend_from_slice(&1u16.to_be_bytes()); // encodingID (Unicode BMP)
    cmap.extend_from_slice(&12u32.to_be_bytes()); // offset
    cmap.extend_from_slice(&cmap_sub);

    // `post` (version 3.0 — no glyph names, 32 bytes)
    let mut post = Vec::with_capacity(32);
    post.extend_from_slice(&0x0003_0000u32.to_be_bytes());
    post.resize(32, 0);

    // Assemble tables in sorted tag order (required by OpenType spec).
    let mut tables: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"cmap", cmap),
        (*b"glyf", glyf),
        (*b"head", head),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx),
        (*b"loca", loca),
        (*b"maxp", maxp),
        (*b"post", post),
    ];
    tables.sort_by_key(|(tag, _)| *tag);

    let num_tables = tables.len() as u16;
    let entry_selector = (num_tables as f32).log2().floor() as u16;
    let search_range = (1u16 << entry_selector) * 16;
    let range_shift = num_tables * 16 - search_range;

    let mut out = Vec::new();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&num_tables.to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&range_shift.to_be_bytes());

    let mut offset = 12 + tables.len() * 16;
    let mut head_offset = 0usize;

    for (tag, data) in &tables {
        if tag == b"head" {
            head_offset = offset;
        }
        let checksum = sfnt_checksum(data);
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum.to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let padded = (data.len() + 3) & !3;
        offset += padded;
    }

    for (_, data) in &tables {
        out.extend_from_slice(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }

    // Patch head.checkSumAdjustment = 0xB1B0AFBA - total_checksum.
    let total_checksum = sfnt_checksum(&out);
    let adjustment = 0xB1B0_AFBAu32.wrapping_sub(total_checksum);
    out[head_offset + 8..head_offset + 12].copy_from_slice(&adjustment.to_be_bytes());

    out
}

fn sfnt_checksum(data: &[u8]) -> u32 {
    let mut sum: u32 = 0;
    for chunk in data.chunks(4) {
        let mut buf = [0u8; 4];
        buf[..chunk.len()].copy_from_slice(chunk);
        sum = sum.wrapping_add(u32::from_be_bytes(buf));
    }
    sum
}

fn contains_rtl_char(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '\u{0590}'..='\u{08FF}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}'
        )
    })
}

fn mirror_bidi_bracket(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        '﴿' => '﴾',
        '﴾' => '﴿',
        other => other,
    }
}

/// Convert a logical Unicode string (e.g. edited Arabic text) into visual left-to-right order
/// for PDF invisible text emission so PDFium / Chrome / Edge / Acrobat select and copy
/// exact un-reversed logical Arabic text (preserving numbers and embedded LTR runs).
pub(crate) fn logical_to_pdf_visual(logical: &str) -> String {
    if !contains_rtl_char(logical) {
        return logical.to_string();
    }
    let bidi = BidiInfo::new(logical, Some(Level::rtl()));
    let mut out = String::with_capacity(logical.len());
    for para in &bidi.paragraphs {
        let line = para.range.clone();
        let (levels, runs) = bidi.visual_runs(para, line);
        for run in runs {
            let slice = &logical[run.clone()];
            let is_rtl = levels.get(run.start).is_some_and(Level::is_rtl);
            if is_rtl {
                for ch in slice.chars().rev() {
                    out.push(mirror_bidi_bracket(ch));
                }
            } else {
                out.push_str(slice);
            }
        }
    }
    out
}
