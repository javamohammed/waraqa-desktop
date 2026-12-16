use serde::{Deserialize, Serialize};

/// Available Waraqa recognition model variants from `ieasybooks-org/waraqa`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModelVariant {
    /// Default FP16 line recognition model (~24.3 MB) — highest accuracy.
    #[default]
    V1Fp16,
    /// Quantized INT8 line recognition model (~14.4 MB) — faster on CPU.
    V1Int8,
}

impl ModelVariant {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V1Fp16 => "v1",
            Self::V1Int8 => "v1-int8",
        }
    }

    pub fn to_waraqa_model(self) -> waraqa::Model {
        match self {
            Self::V1Fp16 => waraqa::Model::V1,
            Self::V1Int8 => waraqa::Model::V1Int8,
        }
    }
}

impl std::fmt::Display for ModelVariant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for ModelVariant {
    type Err = crate::OcrError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "v1" | "v1-fp16" | "fp16" => Ok(Self::V1Fp16),
            "v1-int8" | "int8" => Ok(Self::V1Int8),
            other => Err(crate::OcrError::InvalidConfig(format!(
                "unknown model variant '{other}'; expected 'v1' or 'v1-int8'"
            ))),
        }
    }
}

/// Processing pipeline mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PipelineMode {
    /// Full book layout analysis (`layout.onnx` + `couplets.onnx` + `lines.onnx` + `v1`).
    #[default]
    FullBook,
    /// Fast line detection & recognition only (`lines.onnx` + `v1`).
    FastLines,
}

/// Configuration for initializing and running the OCR engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrConfig {
    /// Reader model variant (`V1Fp16` or `V1Int8`).
    pub variant: ModelVariant,
    /// Full book layout mode vs fast line-only mode.
    pub pipeline_mode: PipelineMode,
    /// CPU intra-op threads per ONNX Runtime session (`>= 1`).
    pub threads: usize,
    /// Automatically detect and correct 90°/270° rotated pages.
    pub auto_orient: bool,
}

impl Default for OcrConfig {
    fn default() -> Self {
        let default_threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(1, 4))
            .unwrap_or(2);
        Self {
            variant: ModelVariant::V1Fp16,
            pipeline_mode: PipelineMode::FullBook,
            threads: default_threads,
            auto_orient: true,
        }
    }
}

/// Axis-aligned bounding box in oriented page pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoundingBox {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl BoundingBox {
    pub fn width(&self) -> f32 {
        (self.x2 - self.x1).max(0.0)
    }

    pub fn height(&self) -> f32 {
        (self.y2 - self.y1).max(0.0)
    }
}

impl From<waraqa::Box2D> for BoundingBox {
    fn from(b: waraqa::Box2D) -> Self {
        Self {
            x1: b.x0,
            y1: b.y0,
            x2: b.x1,
            y2: b.y1,
        }
    }
}

/// A single recognized Arabic text line with bounding box and confidence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecognizedLine {
    pub bounds: BoundingBox,
    /// Text in logical Unicode reading order (with tashkeel and classical glyphs).
    pub text: String,
    /// Raw visual left-to-right CTC string before BiDi reconstruction.
    pub visual: String,
    /// Mean peak CTC probability (`0.0..=1.0`).
    pub confidence: f32,
}

impl From<waraqa::LineResult> for RecognizedLine {
    fn from(line: waraqa::LineResult) -> Self {
        Self {
            bounds: line.bounds.into(),
            text: line.text,
            visual: line.visual,
            confidence: line.confidence,
        }
    }
}

/// OCR result for a single page image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecognizedPage {
    /// Zero-based page index (0 for standalone images).
    pub page_index: usize,
    /// Oriented page width in pixels.
    pub width: u32,
    /// Oriented page height in pixels.
    pub height: u32,
    /// Counter-clockwise rotation applied by auto-orientation (`0`, `90`, or `270`).
    pub rotation: u16,
    /// Recognized text lines ordered in Arabic RTL reading order.
    pub lines: Vec<RecognizedLine>,
    /// Inference elapsed time in milliseconds.
    pub elapsed_ms: u64,
}

impl RecognizedPage {
    /// Join all non-empty lines in reading order with newlines.
    pub fn text(&self) -> String {
        self.lines
            .iter()
            .map(|l| l.text.trim())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Mean confidence across all recognized lines (`0.0` if empty).
    pub fn mean_confidence(&self) -> f32 {
        if self.lines.is_empty() {
            return 0.0;
        }
        let sum: f32 = self.lines.iter().map(|l| l.confidence).sum();
        sum / self.lines.len() as f32
    }
}
