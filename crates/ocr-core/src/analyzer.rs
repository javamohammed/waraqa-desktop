//! Full-book Arabic page analyzer combining OCR lines (`lines.onnx` + `v1`),
//! RT-DETRv2 layout regions (`layout.onnx`), and poetry couplet pairing (`couplets.onnx`)
//! into a clean RTL-ordered [`StructuredPage`].

use std::collections::{HashMap, HashSet};

use image::DynamicImage;

use crate::couplets::{
    CoupletDetector, RuleLayoutSignals, contains_center, median_f32, median_line_height,
};
use crate::document::{
    AnnotatedLine, BlockKind, LayoutBlock, LayoutRegion, PoetryCouplet, SemanticRole,
    StructuredPage,
};
use crate::error::Result;
use crate::layout::LayoutDetector;
use crate::types::{BoundingBox, PipelineMode, RecognizedLine, RecognizedPage};

/// Rotate an image counter-clockwise by `rotation` degrees (`0`, `90`, or `270`)
/// so `layout.onnx` sees the exact same oriented pixel space as `RecognizedPage::lines`.
fn orient_image_for_layout(image: &DynamicImage, rotation: u16) -> DynamicImage {
    match rotation {
        90 => image.rotate270(),
        270 => image.rotate90(),
        180 => image.rotate180(),
        _ => image.clone(),
    }
}

fn is_bare_page_number(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 16 {
        return false;
    }
    let has_digit = t
        .chars()
        .any(|c| matches!(c, '0'..='9' | '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}'));
    has_digit
        && t.chars().all(|c| {
            c.is_whitespace()
                || matches!(
                    c,
                    '0'..='9'
                        | '\u{0660}'..='\u{0669}'
                        | '\u{06F0}'..='\u{06F9}'
                        | '-'
                        | '–'
                        | '—'
                        | '('
                        | ')'
                        | '['
                        | ']'
                        | '/'
                )
        })
}

fn union_bounds(lines: &[RecognizedLine]) -> BoundingBox {
    let mut x1 = f32::INFINITY;
    let mut y1 = f32::INFINITY;
    let mut x2 = f32::NEG_INFINITY;
    let mut y2 = f32::NEG_INFINITY;
    for l in lines {
        x1 = x1.min(l.bounds.x1);
        y1 = y1.min(l.bounds.y1);
        x2 = x2.max(l.bounds.x2);
        y2 = y2.max(l.bounds.y2);
    }
    if !x1.is_finite() {
        return BoundingBox {
            x1: 0.0,
            y1: 0.0,
            x2: 0.0,
            y2: 0.0,
        };
    }
    BoundingBox { x1, y1, x2, y2 }
}

fn region_area(r: &LayoutRegion) -> f32 {
    r.bounds.width() * r.bounds.height()
}

/// Assign each recognized line a semantic role from enclosing `layout.onnx` regions + page-number heuristics.
fn assign_initial_roles(
    lines: &[RecognizedLine],
    regions: &[LayoutRegion],
    page_height: f32,
) -> HashMap<usize, SemanticRole> {
    let mut roles = HashMap::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        let mut role = regions
            .iter()
            .filter(|r| contains_center(r.bounds, line.bounds))
            .min_by(|a, b| region_area(a).total_cmp(&region_area(b)))
            .map(|r| r.role)
            .unwrap_or(SemanticRole::Body);

        // Bare numerals in the top 10% or bottom 10% band are page numbers.
        let cy = 0.5 * (line.bounds.y1 + line.bounds.y2);
        if (cy < 0.10 * page_height || cy > 0.90 * page_height) && is_bare_page_number(&line.text) {
            role = SemanticRole::PageNumber;
        }
        roles.insert(i, role);
    }
    roles
}

/// Classical *turath* & Arabic reading priority bucket:
/// Header -> Heading/Matn/Sharh/Body/Poetry/Caption/Table/Code -> Marginalia -> Footnote -> PageNumber -> Other.
fn role_reading_bucket(role: SemanticRole) -> u8 {
    match role {
        SemanticRole::Header => 0,
        SemanticRole::Heading
        | SemanticRole::Matn
        | SemanticRole::Sharh
        | SemanticRole::Body
        | SemanticRole::Poetry
        | SemanticRole::Caption
        | SemanticRole::Table
        | SemanticRole::Code => 1,
        SemanticRole::Marginalia => 2,
        SemanticRole::Footnote => 3,
        SemanticRole::PageNumber => 4,
        SemanticRole::FigureText | SemanticRole::Other => 5,
    }
}

/// Group lines into horizontal columns (when non-overlapping x-bands exist) and order
/// columns right-to-left (Arabic RTL), sorting rows top-to-bottom within each column.
fn sort_rtl_lines(indices: &[usize], boxes: &[BoundingBox], hm: f32) -> Vec<usize> {
    if indices.len() <= 1 {
        return indices.to_vec();
    }

    // Group horizontally overlapping boxes into columns (matching `rules.py::columns`).
    let mut by_x = indices.to_vec();
    by_x.sort_by(|&a, &b| boxes[a].x1.total_cmp(&boxes[b].x1));

    struct ColGroup {
        max_x2: f32,
        ids: Vec<usize>,
    }

    let mut groups: Vec<ColGroup> = Vec::new();
    for idx in by_x {
        if let Some(last) = groups.last_mut()
            && boxes[idx].x1 <= last.max_x2 - 0.4 * hm
        {
            last.ids.push(idx);
            last.max_x2 = last.max_x2.max(boxes[idx].x2);
        } else {
            groups.push(ColGroup {
                max_x2: boxes[idx].x2,
                ids: vec![idx],
            });
        }
    }

    // Order columns right-to-left (largest max_x2 first) for Arabic RTL reading order.
    groups.sort_by(|a, b| b.max_x2.total_cmp(&a.max_x2));

    let mut ordered = Vec::with_capacity(indices.len());
    for group in groups {
        let mut sorted_by_y = group.ids;
        sorted_by_y.sort_by(|&a, &b| {
            let ca = 0.5 * (boxes[a].y1 + boxes[a].y2);
            let cb = 0.5 * (boxes[b].y1 + boxes[b].y2);
            ca.total_cmp(&cb)
        });

        let mut rows: Vec<(f32, Vec<usize>)> = Vec::new();
        for idx in sorted_by_y {
            let cy = 0.5 * (boxes[idx].y1 + boxes[idx].y2);
            if let Some((row_y, row)) = rows.last_mut()
                && (cy - *row_y).abs() < 0.5 * hm
            {
                row.push(idx);
            } else {
                rows.push((cy, vec![idx]));
            }
        }

        for (_, mut row) in rows {
            row.sort_by(|&a, &b| boxes[b].x2.total_cmp(&boxes[a].x2));
            ordered.extend(row);
        }
    }
    ordered
}

/// Detect paragraph starts based on role changes, vertical spacing gaps, Arabic right-margin
/// indentation, or a preceding short closing line (left edge ending well before the left margin).
fn detect_paragraph_starts(
    order: &[usize],
    boxes: &[BoundingBox],
    roles: &HashMap<usize, SemanticRole>,
    hm: f32,
) -> HashSet<usize> {
    let mut starts = HashSet::new();
    if order.is_empty() {
        return starts;
    }

    let mut x1s: Vec<f32> = order.iter().map(|&i| boxes[i].x1).collect();
    let mut x2s: Vec<f32> = order.iter().map(|&i| boxes[i].x2).collect();
    let median_left = median_f32(&mut x1s);
    let median_right = median_f32(&mut x2s);
    let body_width = (median_right - median_left).max(1.0);

    starts.insert(order[0]);
    for win in order.windows(2) {
        let prev = win[0];
        let curr = win[1];
        let prev_role = roles.get(&prev).copied().unwrap_or(SemanticRole::Body);
        let curr_role = roles.get(&curr).copied().unwrap_or(SemanticRole::Body);

        let gap = boxes[curr].y1 - boxes[prev].y2;
        let indented = (median_right - boxes[curr].x2) > 1.2 * hm;
        // In Arabic RTL, a paragraph's closing line stops noticeably before the left margin.
        let prev_short_end = (boxes[prev].x1 - median_left) > (2.0 * hm).max(0.14 * body_width);

        if curr_role != prev_role
            || curr_role == SemanticRole::Heading
            || prev_role == SemanticRole::Heading
            || gap > 0.85 * hm
            || indented
            || prev_short_end
        {
            starts.insert(curr);
        }
    }
    starts
}

/// Assemble a [`StructuredPage`] in `FastLines` mode without running `layout.onnx` or `couplets.onnx`.
pub fn build_fast_structured_page(page: RecognizedPage) -> StructuredPage {
    let boxes: Vec<BoundingBox> = page.lines.iter().map(|l| l.bounds).collect();
    let hm = if boxes.is_empty() {
        20.0
    } else {
        median_line_height(&boxes)
    };
    let order: Vec<usize> = (0..page.lines.len()).collect();
    let roles: HashMap<usize, SemanticRole> =
        order.iter().map(|&i| (i, SemanticRole::Body)).collect();
    let starts = detect_paragraph_starts(&order, &boxes, &roles, hm);
    let blocks = build_blocks(&page.lines, &order, &roles, &starts, &[]);
    let annotated = order
        .into_iter()
        .map(|i| AnnotatedLine {
            line: page.lines[i].clone(),
            role: SemanticRole::Body,
        })
        .collect();

    StructuredPage {
        page_index: page.page_index,
        width: page.width,
        height: page.height,
        rotation: page.rotation,
        elapsed_ms: page.elapsed_ms,
        layout_mode: PipelineMode::FastLines,
        regions: Vec::new(),
        lines: annotated,
        blocks,
    }
}

/// Analyze a recognized page using `book/layout.onnx` and `book/couplets.onnx` to produce
/// a full semantic [`StructuredPage`] (headings, *matn*, *sharh*, *marginalia*, footnotes,
/// tables, and paired Arabic poetry couplets).
pub fn analyze_full_book_page(
    page: RecognizedPage,
    original_image: &DynamicImage,
    layout_detector: &mut LayoutDetector,
    couplet_detector: &mut CoupletDetector,
) -> Result<StructuredPage> {
    let start = std::time::Instant::now();
    let oriented = orient_image_for_layout(original_image, page.rotation);
    let regions = layout_detector.detect(&oriented)?;

    if page.lines.is_empty() {
        return Ok(StructuredPage {
            page_index: page.page_index,
            width: page.width,
            height: page.height,
            rotation: page.rotation,
            elapsed_ms: page.elapsed_ms + start.elapsed().as_millis() as u64,
            layout_mode: PipelineMode::FullBook,
            regions,
            lines: Vec::new(),
            blocks: Vec::new(),
        });
    }

    let boxes: Vec<BoundingBox> = page.lines.iter().map(|l| l.bounds).collect();
    let texts: Vec<&str> = page.lines.iter().map(|l| l.text.as_str()).collect();
    let hm = median_line_height(&boxes);

    // 1. Assign initial roles from RT-DETRv2 regions + page-number heuristics.
    let mut roles = assign_initial_roles(&page.lines, &regions, page.height as f32);

    // 2. Compute bucketed RTL reading order (Header -> Main flow -> Marginalia -> Footnotes -> PageNum).
    let mut buckets: [Vec<usize>; 6] = Default::default();
    for i in 0..page.lines.len() {
        let r = roles.get(&i).copied().unwrap_or(SemanticRole::Body);
        buckets[role_reading_bucket(r) as usize].push(i);
    }
    let mut order = Vec::with_capacity(page.lines.len());
    for bucket in &buckets {
        order.extend(sort_rtl_lines(bucket, &boxes, hm));
    }

    // 3. Preliminary paragraph starts and couplet model inference.
    let preliminary_starts = detect_paragraph_starts(&order, &boxes, &roles, hm);
    let rule_signals = RuleLayoutSignals {
        order: order.clone(),
        roles: roles.clone(),
        starts: preliminary_starts,
        pairs: Vec::new(),
    };

    let raw_pairs = couplet_detector.detect_pairs(
        &boxes,
        &texts,
        page.width as f32,
        page.height as f32,
        &regions,
        &rule_signals,
    )?;

    // Filter pairs to exclude lines whose roles must never be poetry (code/tables/marginalia/pagenums).
    let mut valid_pairs = Vec::new();
    for (r_idx, l_idx) in raw_pairs {
        let r_role = roles.get(&r_idx).copied().unwrap_or(SemanticRole::Body);
        let l_role = roles.get(&l_idx).copied().unwrap_or(SemanticRole::Body);
        if !r_role.never_verse() && !l_role.never_verse() {
            roles.insert(r_idx, SemanticRole::Poetry);
            roles.insert(l_idx, SemanticRole::Poetry);
            valid_pairs.push((r_idx, l_idx));
        }
    }

    // Recompute final paragraph starts with Poetry roles applied.
    let final_starts = detect_paragraph_starts(&order, &boxes, &roles, hm);
    let blocks = build_blocks(&page.lines, &order, &roles, &final_starts, &valid_pairs);

    let annotated: Vec<AnnotatedLine> = order
        .iter()
        .map(|&i| AnnotatedLine {
            line: page.lines[i].clone(),
            role: roles.get(&i).copied().unwrap_or(SemanticRole::Body),
        })
        .collect();

    Ok(StructuredPage {
        page_index: page.page_index,
        width: page.width,
        height: page.height,
        rotation: page.rotation,
        elapsed_ms: page.elapsed_ms + start.elapsed().as_millis() as u64,
        layout_mode: PipelineMode::FullBook,
        regions,
        lines: annotated,
        blocks,
    })
}

fn build_blocks(
    lines: &[RecognizedLine],
    order: &[usize],
    roles: &HashMap<usize, SemanticRole>,
    starts: &HashSet<usize>,
    pairs: &[(usize, usize)],
) -> Vec<LayoutBlock> {
    let mut partner_of: HashMap<usize, (usize, usize)> = HashMap::new();
    for &(r, l) in pairs {
        partner_of.insert(r, (r, l));
        partner_of.insert(l, (r, l));
    }

    let mut blocks = Vec::new();
    let mut consumed_poetry: HashSet<usize> = HashSet::new();
    let mut active_couplets: Vec<PoetryCouplet> = Vec::new();
    let mut active_group_role: Option<SemanticRole> = None;
    let mut active_group_lines: Vec<RecognizedLine> = Vec::new();

    let flush_prose = |blocks: &mut Vec<LayoutBlock>,
                       role_opt: &mut Option<SemanticRole>,
                       group: &mut Vec<RecognizedLine>| {
        let Some(role) = role_opt.take() else {
            return;
        };
        if group.is_empty() {
            return;
        }
        let taken = std::mem::take(group);
        let bounds = union_bounds(&taken);
        // Reflow prose lines naturally with spaces so DOCX/EPUB/HTML wrap cleanly without stretched breaks;
        // keep explicit newlines only for Code blocks.
        let join_sep = if matches!(role, SemanticRole::Code) {
            "\n"
        } else {
            " "
        };
        let joined = taken
            .iter()
            .map(|l| l.text.trim())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(join_sep);

        let kind = match role {
            SemanticRole::Heading => BlockKind::Heading {
                level: 2,
                text: joined,
                lines: taken,
            },
            SemanticRole::Footnote => BlockKind::Footnote {
                text: joined,
                lines: taken,
            },
            SemanticRole::Table => {
                let rows = taken
                    .iter()
                    .map(|l| vec![l.text.trim().to_string()])
                    .collect();
                BlockKind::Table { rows, lines: taken }
            }
            SemanticRole::Code => BlockKind::Code {
                text: joined,
                lines: taken,
            },
            SemanticRole::Header | SemanticRole::PageNumber => BlockKind::HeaderFooter {
                role,
                text: joined,
                lines: taken,
            },
            other => BlockKind::Paragraph {
                role: other,
                text: joined,
                lines: taken,
            },
        };
        blocks.push(LayoutBlock { kind, bounds });
    };

    let flush_poetry = |blocks: &mut Vec<LayoutBlock>, couplets: &mut Vec<PoetryCouplet>| {
        if couplets.is_empty() {
            return;
        }
        let taken = std::mem::take(couplets);
        let all_lines: Vec<RecognizedLine> = taken
            .iter()
            .flat_map(|c| [c.right_hemistich.clone(), c.left_hemistich.clone()])
            .collect();
        let bounds = union_bounds(&all_lines);
        blocks.push(LayoutBlock {
            kind: BlockKind::Poetry { couplets: taken },
            bounds,
        });
    };

    for &idx in order {
        let role = roles.get(&idx).copied().unwrap_or(SemanticRole::Body);

        if role == SemanticRole::Poetry
            && let Some(&(r_idx, l_idx)) = partner_of.get(&idx)
        {
            if consumed_poetry.contains(&idx) {
                continue;
            }
            flush_prose(&mut blocks, &mut active_group_role, &mut active_group_lines);
            consumed_poetry.insert(r_idx);
            consumed_poetry.insert(l_idx);
            active_couplets.push(PoetryCouplet {
                right_hemistich: lines[r_idx].clone(),
                left_hemistich: lines[l_idx].clone(),
            });
            continue;
        }

        flush_poetry(&mut blocks, &mut active_couplets);

        let must_break = active_group_role.is_some_and(|prev| prev != role)
            || (starts.contains(&idx) && !active_group_lines.is_empty());
        if must_break {
            flush_prose(&mut blocks, &mut active_group_role, &mut active_group_lines);
        }

        active_group_role = Some(role);
        active_group_lines.push(lines[idx].clone());
    }

    flush_poetry(&mut blocks, &mut active_couplets);
    flush_prose(&mut blocks, &mut active_group_role, &mut active_group_lines);
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_line(x1: f32, y1: f32, x2: f32, y2: f32, text: &str) -> RecognizedLine {
        RecognizedLine {
            bounds: BoundingBox { x1, y1, x2, y2 },
            text: text.to_string(),
            visual: text.to_string(),
            confidence: 0.98,
        }
    }

    #[test]
    fn groups_turath_heading_matn_poetry_and_footnote_in_rtl_order() {
        let lines = vec![
            mk_line(300.0, 50.0, 700.0, 90.0, "باب المياه"),
            mk_line(
                100.0,
                140.0,
                900.0,
                175.0,
                "المتن: المياه التي يجوز التطهير بها سبع",
            ),
            mk_line(520.0, 220.0, 880.0, 255.0, "قفا نبك من ذكرى حبيب ومنزل"),
            mk_line(120.0, 222.0, 480.0, 257.0, "بسقط اللوى بين الدخول فحومل"),
            mk_line(
                100.0,
                920.0,
                900.0,
                950.0,
                "(1) أخرجه البخاري في كتاب الوضوء.",
            ),
        ];
        let roles = HashMap::from([
            (0, SemanticRole::Heading),
            (1, SemanticRole::Matn),
            (2, SemanticRole::Poetry),
            (3, SemanticRole::Poetry),
            (4, SemanticRole::Footnote),
        ]);
        let order = vec![0, 1, 2, 3, 4];
        let starts = HashSet::from([0, 1, 2, 4]);
        let pairs = vec![(2, 3)];

        let blocks = build_blocks(&lines, &order, &roles, &starts, &pairs);
        assert_eq!(blocks.len(), 4);
        assert!(matches!(blocks[0].kind, BlockKind::Heading { .. }));
        assert!(matches!(
            blocks[1].kind,
            BlockKind::Paragraph {
                role: SemanticRole::Matn,
                ..
            }
        ));
        assert!(matches!(blocks[2].kind, BlockKind::Poetry { .. }));
        assert!(matches!(blocks[3].kind, BlockKind::Footnote { .. }));

        let page = StructuredPage {
            page_index: 0,
            width: 1000,
            height: 1000,
            rotation: 0,
            elapsed_ms: 100,
            layout_mode: PipelineMode::FullBook,
            regions: Vec::new(),
            lines: Vec::new(),
            blocks,
        };
        let md = page.to_markdown();
        assert!(md.contains("## باب المياه"));
        assert!(md.contains("> المتن:"));
        assert!(md.contains("| الصدر | العجز |"));
        assert!(md.contains("**الحواشي:**"));
    }

    #[test]
    fn sort_rtl_lines_reads_right_column_before_left_column() {
        let boxes = vec![
            BoundingBox {
                x1: 50.0,
                y1: 100.0,
                x2: 420.0,
                y2: 130.0,
            }, // 0: left col row 1
            BoundingBox {
                x1: 50.0,
                y1: 150.0,
                x2: 420.0,
                y2: 180.0,
            }, // 1: left col row 2
            BoundingBox {
                x1: 520.0,
                y1: 100.0,
                x2: 900.0,
                y2: 130.0,
            }, // 2: right col row 1
            BoundingBox {
                x1: 520.0,
                y1: 150.0,
                x2: 900.0,
                y2: 180.0,
            }, // 3: right col row 2
        ];
        let ordered = sort_rtl_lines(&[0, 1, 2, 3], &boxes, 30.0);
        assert_eq!(ordered, vec![2, 3, 0, 1]);
    }

    #[test]
    fn prose_reflows_with_spaces_and_splits_after_short_closing_line() {
        let lines = vec![
            mk_line(100.0, 100.0, 900.0, 130.0, "السطر الأول من الفقرة الأولى"),
            mk_line(500.0, 145.0, 900.0, 175.0, "نهاية قصيرة."),
            mk_line(100.0, 190.0, 900.0, 220.0, "السطر الأول من الفقرة الثانية"),
            mk_line(100.0, 235.0, 900.0, 265.0, "تكملة الفقرة الثانية."),
        ];
        let boxes: Vec<BoundingBox> = lines.iter().map(|l| l.bounds).collect();
        let roles: HashMap<usize, SemanticRole> =
            (0..lines.len()).map(|i| (i, SemanticRole::Body)).collect();
        let order = vec![0, 1, 2, 3];
        let starts = detect_paragraph_starts(&order, &boxes, &roles, 30.0);
        let blocks = build_blocks(&lines, &order, &roles, &starts, &[]);

        assert_eq!(
            blocks.len(),
            2,
            "expected 2 paragraphs split after short closing line"
        );
        match &blocks[0].kind {
            BlockKind::Paragraph { text, .. } => {
                assert_eq!(text, "السطر الأول من الفقرة الأولى نهاية قصيرة.");
                assert!(!text.contains('\n'));
            }
            other => panic!("unexpected block: {other:?}"),
        }
        match &blocks[1].kind {
            BlockKind::Paragraph { text, .. } => {
                assert_eq!(text, "السطر الأول من الفقرة الثانية تكملة الفقرة الثانية.");
            }
            other => panic!("unexpected block: {other:?}"),
        }
    }
}
