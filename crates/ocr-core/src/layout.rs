//! Pure-Rust ONNX Runtime layout detector for `book/layout.onnx`
//! (RT-DETRv2 Docling Heron fine-tuned on classical Arabic *turath* books — 20 classes).

use std::path::Path;

use image::DynamicImage;
use image::imageops::FilterType;
use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;

use crate::document::{LayoutRegion, SemanticRole};
use crate::error::{OcrError, Result};
use crate::runtime::build_cpu_session;
use crate::types::BoundingBox;

/// Default 20 classical *turath* + Docling Heron layout labels (fallback if model metadata omits them).
const DEFAULT_LAYOUT_LABELS: &[&str] = &[
    "caption",
    "footnote",
    "formula",
    "list_item",
    "page_footer",
    "page_header",
    "picture",
    "section_header",
    "table",
    "text",
    "title",
    "document_index",
    "code",
    "checkbox_selected",
    "checkbox_unselected",
    "form",
    "key_value_region",
    "matn",
    "sharh",
    "marginalia",
];

/// RT-DETRv2 document layout detector backed by `book/layout.onnx`.
pub struct LayoutDetector {
    session: Session,
    labels: Vec<String>,
    input_size: u32,
    threshold: f32,
}

impl LayoutDetector {
    /// Load `book/layout.onnx` using the shared ONNX Runtime [`Environment`].
    pub fn load(
        environment: &Environment,
        model_path: &Path,
        threads: usize,
        threshold: f32,
    ) -> Result<Self> {
        if !model_path.is_file() {
            return Err(OcrError::ModelMissing {
                name: "layout.onnx".into(),
                path: model_path.to_path_buf(),
            });
        }

        let session = build_cpu_session(environment, model_path, threads)?;
        let meta = session
            .metadata()
            .map_err(|e| OcrError::Inference(format!("reading layout.onnx metadata: {e}")))?;

        let labels: Vec<String> = match meta.custom("labels") {
            Some(raw) => serde_json::from_str(&raw).map_err(|e| OcrError::ModelVerification {
                name: "layout.onnx".into(),
                reason: format!("invalid 'labels' metadata JSON: {e}"),
            })?,
            None => DEFAULT_LAYOUT_LABELS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
        };

        let input_size: u32 = meta
            .custom("input_size")
            .and_then(|s| s.parse().ok())
            .unwrap_or(640);
        drop(meta);

        Ok(Self {
            session,
            labels,
            input_size,
            threshold,
        })
    }

    /// Configured class labels read from the ONNX model.
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// Detect semantic document regions on an already-oriented page image.
    pub fn detect(&mut self, page: &DynamicImage) -> Result<Vec<LayoutRegion>> {
        let orig_w = page.width() as f32;
        let orig_h = page.height() as f32;
        if orig_w <= 0.0 || orig_h <= 0.0 {
            return Ok(Vec::new());
        }

        let size = self.input_size;
        let rgb = page.to_rgb8();
        let resized = image::imageops::resize(&rgb, size, size, FilterType::Triangle);

        let plane = (size * size) as usize;
        let mut chw = vec![0.0f32; 3 * plane];
        for (idx, px) in resized.pixels().enumerate() {
            chw[idx] = f32::from(px[0]) / 255.0;
            chw[plane + idx] = f32::from(px[1]) / 255.0;
            chw[2 * plane + idx] = f32::from(px[2]) / 255.0;
        }

        let input_tensor = Tensor::from_array(([1usize, 3, size as usize, size as usize], chw))
            .map_err(|e| OcrError::Inference(format!("creating layout input tensor: {e}")))?;

        let outputs = self
            .session
            .run(ort::inputs!["image" => input_tensor])
            .map_err(|e| OcrError::Inference(format!("running layout.onnx: {e}")))?;

        let (logits_shape, logits_data) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| OcrError::Inference(format!("extracting layout logits: {e}")))?;
        let (boxes_shape, boxes_data) = outputs[1]
            .try_extract_tensor::<f32>()
            .map_err(|e| OcrError::Inference(format!("extracting layout boxes: {e}")))?;

        if logits_shape.len() != 3 || boxes_shape.len() != 3 || boxes_shape[2] != 4 {
            return Err(OcrError::Inference(format!(
                "unexpected layout.onnx output shapes: logits={logits_shape:?}, boxes={boxes_shape:?}"
            )));
        }

        let n_queries = logits_shape[1] as usize;
        let n_classes = logits_shape[2] as usize;

        Ok(regions_from_outputs(
            logits_data,
            boxes_data,
            n_queries,
            n_classes,
            &self.labels,
            orig_w,
            orig_h,
            self.threshold,
        ))
    }
}

/// RT-DETRv2 post-processing: `logits [queries, classes]` + `boxes [queries, (cx, cy, w, h)]` -> regions.
#[allow(clippy::too_many_arguments)]
pub fn regions_from_outputs(
    logits: &[f32],
    boxes: &[f32],
    n_queries: usize,
    n_classes: usize,
    labels: &[String],
    width: f32,
    height: f32,
    threshold: f32,
) -> Vec<LayoutRegion> {
    if n_queries == 0
        || n_classes == 0
        || logits.len() < n_queries * n_classes
        || boxes.len() < n_queries * 4
    {
        return Vec::new();
    }

    let mut scored: Vec<(usize, f32)> = logits[..n_queries * n_classes]
        .iter()
        .enumerate()
        .map(|(k, &v)| (k, 1.0 / (1.0 + (-v).exp())))
        .collect();

    // Stable descending sort by sigmoid score; take top `n_queries`.
    scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut regions = Vec::new();
    for (k, score) in scored.into_iter().take(n_queries) {
        if score <= threshold {
            break;
        }
        let q = k / n_classes;
        let c = k % n_classes;
        let label = labels
            .get(c)
            .cloned()
            .unwrap_or_else(|| format!("class_{c}"));

        let b_off = q * 4;
        let cx = boxes[b_off];
        let cy = boxes[b_off + 1];
        let bw = boxes[b_off + 2];
        let bh = boxes[b_off + 3];

        let x1 = ((cx - bw * 0.5) * width).clamp(0.0, width);
        let y1 = ((cy - bh * 0.5) * height).clamp(0.0, height);
        let x2 = ((cx + bw * 0.5) * width).clamp(0.0, width);
        let y2 = ((cy + bh * 0.5) * height).clamp(0.0, height);

        let role = SemanticRole::from_layout_label(&label);
        regions.push(LayoutRegion {
            label,
            role,
            bounds: BoundingBox { x1, y1, x2, y2 },
            score,
        });
    }

    regions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtdetr_postprocessing_decodes_boxes_and_filters_threshold() {
        let labels = vec!["section_header".into(), "matn".into(), "footnote".into()];
        // 2 queries x 3 classes:
        // q0: class 1 (matn) logit = +2.0 (sigmoid ~0.88)
        // q1: class 2 (footnote) logit = -1.0 (sigmoid ~0.27 < 0.3)
        let logits = vec![-2.0, 2.0, -3.0, -2.0, -2.0, -1.0];
        let boxes = vec![
            0.5, 0.25, 0.8, 0.2, // q0 -> x=[100..900], y=[150..350] on 1000x1000
            0.5, 0.9, 0.8, 0.1,
        ];

        let regions = regions_from_outputs(&logits, &boxes, 2, 3, &labels, 1000.0, 1000.0, 0.3);
        assert_eq!(regions.len(), 1);
        assert_eq!(regions[0].label, "matn");
        assert_eq!(regions[0].role, SemanticRole::Matn);
        assert!((regions[0].bounds.x1 - 100.0).abs() < 1e-2);
        assert!((regions[0].bounds.x2 - 900.0).abs() < 1e-2);
        assert!((regions[0].bounds.y1 - 150.0).abs() < 1e-2);
        assert!((regions[0].bounds.y2 - 350.0).abs() < 1e-2);
    }
}
