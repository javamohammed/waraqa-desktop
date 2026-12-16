//! Pure-Rust ONNX Runtime Arabic poetry couplet detector (`book/couplets.onnx`)
//! implementing the exact 59-feature per-line and 10-feature pairwise transformer inputs
//! from `ieasybooks/waraqa`, plus Arabic rhyme (*rawi*) verification.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;

use crate::document::{LayoutRegion, SemanticRole};
use crate::error::{OcrError, Result};
use crate::runtime::build_cpu_session;
use crate::types::BoundingBox;

const ROLES: &[&str] = &[
    "body",
    "heading",
    "header",
    "pagenum",
    "footnote",
    "poetry",
    "caption",
    "table",
    "figure_text",
    "other",
];

const REGIONS: &[&str] = &[
    "text",
    "section_header",
    "page_header",
    "page_footer",
    "footnote",
    "caption",
    "picture",
    "table",
    "formula",
    "list_item",
    "ornament",
];

const N_BASE: usize = 33 + REGIONS.len() + 2; // 46
const N_FEATURES: usize = N_BASE + ROLES.len() + 3; // 59
const N_PAIRWISE: usize = 10;

const FIGURE_PREFIXES: &[&str] = &[
    "شكل",
    "جدول",
    "رسم",
    "صورة",
    "خريطة",
    "لوحة",
    "مخطط",
    "شکل",
    "نمودار",
    "تصویر",
    "عکس",
    "نقشه",
];

/// Preliminary layout signals fed into `book/couplets.onnx`.
#[derive(Debug, Clone, Default)]
pub struct RuleLayoutSignals {
    pub order: Vec<usize>,
    pub roles: HashMap<usize, SemanticRole>,
    pub starts: HashSet<usize>,
    pub pairs: Vec<(usize, usize)>,
}

/// ONNX transformer that pairs right (*sadr*) and left (*ajuz*) hemistichs of Arabic verse couplets.
pub struct CoupletDetector {
    session: Session,
}

impl CoupletDetector {
    /// Load `book/couplets.onnx` using the shared ONNX Runtime [`Environment`].
    pub fn load(environment: &Environment, model_path: &Path, threads: usize) -> Result<Self> {
        if !model_path.is_file() {
            return Err(OcrError::ModelMissing {
                name: "couplets.onnx".into(),
                path: model_path.to_path_buf(),
            });
        }
        let session = build_cpu_session(environment, model_path, threads)?;
        Ok(Self { session })
    }

    /// Detect mutual `(right_hemistich_idx, left_hemistich_idx)` couplet pairs on a page.
    pub fn detect_pairs(
        &mut self,
        boxes: &[BoundingBox],
        texts: &[&str],
        width: f32,
        height: f32,
        regions: &[LayoutRegion],
        rules: &RuleLayoutSignals,
    ) -> Result<Vec<(usize, usize)>> {
        let n = boxes.len();
        if n < 2 || width <= 0.0 || height <= 0.0 {
            return Ok(Vec::new());
        }

        let (f, g) = build_features(boxes, texts, width, height, regions, rules);
        let lines_tensor = Tensor::from_array(([1usize, n, N_FEATURES], f))
            .map_err(|e| OcrError::Inference(format!("creating couplets lines tensor: {e}")))?;
        let pair_tensor = Tensor::from_array(([1usize, n, n, N_PAIRWISE], g))
            .map_err(|e| OcrError::Inference(format!("creating couplets pairwise tensor: {e}")))?;

        let outputs = self
            .session
            .run(ort::inputs!["lines" => lines_tensor, "pairwise" => pair_tensor])
            .map_err(|e| OcrError::Inference(format!("running couplets.onnx: {e}")))?;

        let (shape, scores) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| OcrError::Inference(format!("extracting couplets scores: {e}")))?;

        if shape.len() != 3 || shape[1] as usize != n {
            return Err(OcrError::Inference(format!(
                "unexpected couplets.onnx output shape: {shape:?}"
            )));
        }
        let cols = shape[2] as usize;

        // Argmax partner per line.
        let mut partner = vec![cols; n];
        for i in 0..n {
            let row = &scores[i * cols..(i + 1) * cols];
            let mut best_j = 0usize;
            let mut best_val = f32::NEG_INFINITY;
            for (j, &v) in row.iter().enumerate() {
                if v > best_val {
                    best_val = v;
                    best_j = j;
                }
            }
            partner[i] = best_j;
        }

        // Mutual pairs only, ordered right hemistich (larger x2) first.
        let mut pairs = Vec::new();
        for i in 0..n {
            let j = partner[i];
            if j < n && partner[j] == i && i < j {
                if boxes[i].x2 >= boxes[j].x2 {
                    pairs.push((i, j));
                } else {
                    pairs.push((j, i));
                }
            }
        }

        Ok(pairs)
    }
}

fn role_alias(role: SemanticRole) -> &'static str {
    match role {
        SemanticRole::Matn | SemanticRole::Sharh => "body",
        SemanticRole::Marginalia => "footnote",
        SemanticRole::Code => "other",
        other => other.as_str(),
    }
}

fn region_alias(label: &str) -> &str {
    match label {
        "title" => "section_header",
        "code" | "matn" | "sharh" | "key_value_region" | "form" | "document_index" => "text",
        "marginalia" => "footnote",
        "checkbox_selected" | "checkbox_unselected" => "ornament",
        other => other,
    }
}

pub(crate) fn median_f32(values: &mut [f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f32::total_cmp);
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        0.5 * (values[mid - 1] + values[mid])
    }
}

fn percentile_f32(values: &[f32], pct: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    if sorted.len() == 1 {
        return sorted[0];
    }
    let pos = (pct / 100.0) * (sorted.len() - 1) as f32;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - lo as f32;
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

pub(crate) fn median_line_height(boxes: &[BoundingBox]) -> f32 {
    let mut hs: Vec<f32> = boxes.iter().map(|b| (b.y2 - b.y1).max(1.0)).collect();
    median_f32(&mut hs).max(4.0)
}

fn box_area(b: BoundingBox) -> f32 {
    b.width() * b.height()
}

pub(crate) fn contains_center(outer: BoundingBox, inner: BoundingBox) -> bool {
    let cx = 0.5 * (inner.x1 + inner.x2);
    let cy = 0.5 * (inner.y1 + inner.y2);
    cx >= outer.x1 && cx <= outer.x2 && cy >= outer.y1 && cy <= outer.y2
}

fn enclosing_region(b: BoundingBox, regions: &[LayoutRegion]) -> Option<&LayoutRegion> {
    regions
        .iter()
        .filter(|r| contains_center(r.bounds, b))
        .min_by(|a, c| box_area(a.bounds).total_cmp(&box_area(c.bounds)))
}

fn is_numeric_punct_only(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| {
            c.is_whitespace()
                || matches!(
                    c,
                    '-' | '–'
                        | '—'
                        | '('
                        | ')'
                        | '['
                        | ']'
                        | '.'
                        | ':'
                        | '/'
                        | '0'..='9'
                        | '\u{0660}'..='\u{0669}'
                        | '\u{06F0}'..='\u{06F9}'
                )
        })
}

fn starts_with_numbered_item(s: &str) -> bool {
    let mut chars = s.chars().peekable();
    let mut has_digit = false;
    while let Some(&c) = chars.peek() {
        if matches!(c, '0'..='9' | '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}') {
            has_digit = true;
            chars.next();
        } else {
            break;
        }
    }
    if !has_digit {
        return false;
    }
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else {
            break;
        }
    }
    matches!(chars.peek(), Some('.' | '-' | ')'))
}

fn build_features(
    boxes: &[BoundingBox],
    texts: &[&str],
    width: f32,
    height: f32,
    regions: &[LayoutRegion],
    rules: &RuleLayoutSignals,
) -> (Vec<f32>, Vec<f32>) {
    let n = boxes.len();
    let hm = median_line_height(boxes);

    let x0: Vec<f32> = boxes.iter().map(|b| b.x1).collect();
    let y0: Vec<f32> = boxes.iter().map(|b| b.y1).collect();
    let x1: Vec<f32> = boxes.iter().map(|b| b.x2).collect();
    let y1: Vec<f32> = boxes.iter().map(|b| b.y2).collect();
    let cx: Vec<f32> = (0..n).map(|i| 0.5 * (x0[i] + x1[i])).collect();
    let cy: Vec<f32> = (0..n).map(|i| 0.5 * (y0[i] + y1[i])).collect();
    let w: Vec<f32> = (0..n).map(|i| (x1[i] - x0[i]).max(0.0)).collect();
    let h: Vec<f32> = (0..n).map(|i| (y1[i] - y0[i]).max(0.0)).collect();

    let tx0 = percentile_f32(&x0, 10.0);
    let tx1 = percentile_f32(&x1, 90.0);
    let ty0 = y0.iter().copied().fold(f32::INFINITY, f32::min);
    let ty1 = y1.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let th = (ty1 - ty0).max(1.0);
    let mut w_copy = w.clone();
    let median_w = median_f32(&mut w_copy).max(1.0);

    let mut f = vec![0.0f32; n * N_FEATURES];

    let mut position = HashMap::with_capacity(rules.order.len());
    for (k, &idx) in rules.order.iter().enumerate() {
        position.insert(idx, k);
    }
    let mut partner_map = HashMap::new();
    for &(a, b) in &rules.pairs {
        partner_map.insert(a, b);
        partner_map.insert(b, a);
    }

    for i in 0..n {
        let row_off = i * N_FEATURES;
        f[row_off] = x0[i] / width;
        f[row_off + 1] = x1[i] / width;
        f[row_off + 2] = y0[i] / height;
        f[row_off + 3] = y1[i] / height;
        f[row_off + 4] = w[i] / width;
        f[row_off + 5] = (h[i] / hm / 3.0).clamp(0.0, 3.0);
        f[row_off + 6] = cx[i] / width;
        f[row_off + 7] = cy[i] / height;
        f[row_off + 8] = ((tx1 - x1[i]) / hm / 10.0).clamp(-1.0, 3.0);
        f[row_off + 9] = ((x0[i] - tx0) / hm / 10.0).clamp(-1.0, 3.0);
        f[row_off + 10] = (y0[i] - ty0) / th;
        f[row_off + 11] = (ty1 - y1[i]) / th;
        f[row_off + 12] = (w[i] / median_w).clamp(0.0, 3.0);

        let mut best_up: Option<(usize, f32)> = None;
        let mut best_down: Option<(usize, f32)> = None;
        let mut row_count = 0usize;
        let mut row_right_count = 0usize;
        let mut row_heights = Vec::new();

        for j in 0..n {
            if (cy[j] - cy[i]).abs() < 0.5 * hm {
                row_count += 1;
                row_heights.push(h[j]);
                if x1[j] > x1[i] {
                    row_right_count += 1;
                }
            }
            if j == i {
                continue;
            }
            let horiz_overlap = x1[j].min(x1[i]) - x0[j].max(x0[i]);
            if horiz_overlap > 0.3 * w[j].min(w[i]) {
                if y1[j] <= cy[i] && best_up.is_none_or(|(_, prev_y1)| y1[j] > prev_y1) {
                    best_up = Some((j, y1[j]));
                }
                if y0[j] >= cy[i] && best_down.is_none_or(|(_, prev_y0)| y0[j] < prev_y0) {
                    best_down = Some((j, y0[j]));
                }
            }
        }

        f[row_off + 13] = match best_up {
            Some((_, y1_max)) => ((y0[i] - y1_max) / hm / 5.0).clamp(0.0, 3.0),
            None => 3.0,
        };
        f[row_off + 14] = match best_down {
            Some((_, y0_min)) => ((y0_min - y1[i]) / hm / 5.0).clamp(0.0, 3.0),
            None => 3.0,
        };
        f[row_off + 15] = row_count as f32 / 4.0;
        f[row_off + 16] = row_right_count as f32 / 4.0;
        let row_med_h = median_f32(&mut row_heights);
        f[row_off + 17] = (row_med_h / h[i].max(1.0)).clamp(0.0, 3.0);

        if let Some((j, _)) = best_up {
            f[row_off + 18] = ((x1[j] - x1[i]) / hm / 5.0).clamp(-3.0, 3.0);
            f[row_off + 19] = ((x0[i] - x0[j]) / hm / 5.0).clamp(-3.0, 3.0);
            f[row_off + 20] = (h[j] / h[i].max(1.0)).clamp(0.0, 3.0);
        }
        if let Some((j, _)) = best_down {
            f[row_off + 21] = ((x1[j] - x1[i]) / hm / 5.0).clamp(-3.0, 3.0);
            f[row_off + 22] = (h[j] / h[i].max(1.0)).clamp(0.0, 3.0);
        }

        let t = texts.get(i).copied().unwrap_or("").trim();
        let char_len = t.chars().count();
        f[row_off + 23] = if !t.is_empty() { 1.0 } else { 0.0 };
        f[row_off + 24] = char_len.min(200) as f32 / 100.0;
        f[row_off + 25] = if is_numeric_punct_only(t) { 1.0 } else { 0.0 };
        f[row_off + 26] = if t
            .chars()
            .next()
            .is_some_and(|c| matches!(c, '-' | '–' | '—' | '•' | '▪' | '*'))
        {
            1.0
        } else {
            0.0
        };
        f[row_off + 27] = if starts_with_numbered_item(t) {
            1.0
        } else {
            0.0
        };
        f[row_off + 28] = if FIGURE_PREFIXES.iter().any(|p| t.starts_with(p)) {
            1.0
        } else {
            0.0
        };
        f[row_off + 29] = if t.ends_with(':') { 1.0 } else { 0.0 };
        let ascii_alpha = t.chars().filter(|c| c.is_ascii_alphabetic()).count();
        f[row_off + 30] = ascii_alpha as f32 / char_len.max(1) as f32;
        f[row_off + 31] = width / height;
        f[row_off + 32] = n as f32 / 100.0;

        if let Some(reg) = enclosing_region(boxes[i], regions) {
            let mapped = region_alias(&reg.label);
            if let Some(pos) = REGIONS.iter().position(|&r| r == mapped) {
                f[row_off + 33 + pos] = 1.0;
            }
            f[row_off + 34 + REGIONS.len()] = reg.score;
        } else {
            f[row_off + 33 + REGIONS.len()] = 1.0;
        }

        let raw_role = rules.roles.get(&i).copied().unwrap_or(SemanticRole::Body);
        let mapped_role = role_alias(raw_role);
        let role_idx = ROLES.iter().position(|&r| r == mapped_role).unwrap_or(0);
        f[row_off + N_BASE + role_idx] = 1.0;
        f[row_off + N_BASE + ROLES.len()] = if rules.starts.contains(&i) { 1.0 } else { 0.0 };
        f[row_off + N_BASE + ROLES.len() + 1] = if partner_map.contains_key(&i) {
            1.0
        } else {
            0.0
        };
        f[row_off + N_BASE + ROLES.len() + 2] =
            *position.get(&i).unwrap_or(&n) as f32 / n.max(1) as f32;
    }

    let mut g = vec![0.0f32; n * n * N_PAIRWISE];
    for pair_win in rules.order.windows(2) {
        let p = pair_win[0];
        let q = pair_win[1];
        if p < n && q < n {
            g[(p * n + q) * N_PAIRWISE + 8] = 1.0;
        }
    }
    for (&p, &q) in &partner_map {
        if p < n && q < n {
            g[(p * n + q) * N_PAIRWISE + 9] = 1.0;
        }
    }

    for i in 0..n {
        for j in 0..n {
            let off = (i * n + j) * N_PAIRWISE;
            g[off] = (cx[j] - cx[i]) / width;
            g[off + 1] = (cy[j] - cy[i]) / height;
            g[off + 2] = ((y0[j] - y1[i]) / hm / 5.0).clamp(-3.0, 3.0);
            g[off + 3] = ((x1[j] - x0[i]) / hm / 10.0).clamp(-3.0, 3.0);
            let min_w = w[i].min(w[j]).max(1.0);
            let min_h = h[i].min(h[j]).max(1.0);
            g[off + 4] = ((x1[i].min(x1[j]) - x0[i].max(x0[j])) / min_w).clamp(-2.0, 1.0);
            g[off + 5] = ((y1[i].min(y1[j]) - y0[i].max(y0[j])) / min_h).clamp(-2.0, 1.0);
            g[off + 6] = ((x1[j] - x1[i]) / hm / 10.0).clamp(-3.0, 3.0);
            g[off + 7] = ((x0[j] - x0[i]) / hm / 10.0).clamp(-3.0, 3.0);
        }
    }

    (f, g)
}

/// Strip Arabic diacritics (*tashkeel*) and tatweel to inspect base Arabic letters for rhyme checks.
pub fn strip_arabic_diacritics(text: &str) -> String {
    text.chars()
        .filter(|&c| {
            !matches!(
                c,
                '\u{0610}'..='\u{061A}'
                    | '\u{064B}'..='\u{065F}'
                    | '\u{0670}'
                    | '\u{06D6}'..='\u{06ED}'
                    | '\u{0640}'
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_dimensions_match_waraqa_schema() {
        assert_eq!(N_BASE, 46);
        assert_eq!(N_FEATURES, 59);
        assert_eq!(N_PAIRWISE, 10);

        let boxes = vec![
            BoundingBox {
                x1: 500.0,
                y1: 100.0,
                x2: 900.0,
                y2: 140.0,
            },
            BoundingBox {
                x1: 80.0,
                y1: 102.0,
                x2: 460.0,
                y2: 142.0,
            },
        ];
        let texts = ["قفا نبك من ذكرى حبيب ومنزل", "بسقط اللوى بين الدخول فحومل"];
        let rules = RuleLayoutSignals {
            order: vec![0, 1],
            roles: HashMap::from([(0, SemanticRole::Poetry), (1, SemanticRole::Poetry)]),
            starts: HashSet::from([0]),
            pairs: vec![(0, 1)],
        };
        let (f, g) = build_features(&boxes, &texts, 1000.0, 1400.0, &[], &rules);
        assert_eq!(f.len(), 2 * 59);
        assert_eq!(g.len(), 2 * 2 * 10);
        // Pairwise adjacency flags
        assert_eq!(g[10 + 8], 1.0); // order 0 -> 1
        assert_eq!(g[10 + 9], 1.0); // partner 0 <-> 1
    }

    #[test]
    fn strip_arabic_diacritics_preserves_base_letters() {
        assert_eq!(strip_arabic_diacritics("الْحَمْدُ لِلَّهِ"), "الحمد لله");
    }
}
