//! High-level Waraqa OCR engine wrapping `waraqa::Waraqa`, `LayoutDetector` (`book/layout.onnx`),
//! and `CoupletDetector` (`book/couplets.onnx`) on a single shared ONNX Runtime environment.

use std::path::Path;
use std::time::Instant;

use image::DynamicImage;
use ort::environment::Environment;

use crate::analyzer::{analyze_full_book_page, build_fast_structured_page};
use crate::couplets::CoupletDetector;
use crate::document::StructuredPage;
use crate::error::{OcrError, Result};
use crate::layout::LayoutDetector;
use crate::models::{ModelArtifact, ModelManager};
use crate::runtime::shared_environment;
use crate::types::{OcrConfig, PipelineMode, RecognizedLine, RecognizedPage};

/// Reusable CPU Arabic OCR engine powered by Waraqa ONNX models.
pub struct OcrEngine {
    inner: waraqa::Waraqa,
    layout: Option<LayoutDetector>,
    couplets: Option<CoupletDetector>,
    env: Environment,
    config: OcrConfig,
}

impl OcrEngine {
    /// Load the Waraqa OCR engine from verified models managed by `manager`.
    ///
    /// - In [`PipelineMode::FastLines`]: loads `v1`/`v1-int8` + `lines.onnx`.
    /// - In [`PipelineMode::FullBook`]: additionally loads `layout.onnx` + `couplets.onnx`
    ///   sharing the exact same ONNX Runtime environment.
    pub fn load(
        manager: &ModelManager,
        runtime_path: Option<&Path>,
        config: OcrConfig,
    ) -> Result<Self> {
        if config.threads == 0 {
            return Err(OcrError::InvalidConfig("threads must be at least 1".into()));
        }

        // Verify all artifacts required by the selected variant & pipeline mode.
        manager.verify_required(config.variant, config.pipeline_mode)?;

        let env = shared_environment(runtime_path)?;
        let opts = waraqa::InferenceOptions {
            threads: config.threads,
            load_line_detector: true,
            auto_orient: config.auto_orient,
        };

        let inner = waraqa::Waraqa::load_with_environment(
            config.variant.to_waraqa_model(),
            manager.models_dir(),
            &opts,
            &env,
        )
        .map_err(|e| OcrError::Inference(e.to_string()))?;

        let (layout, couplets) = if config.pipeline_mode == PipelineMode::FullBook {
            let layout_det = LayoutDetector::load(
                &env,
                &manager.artifact_path(ModelArtifact::LayoutDetector),
                config.threads,
                0.3,
            )?;
            let couplet_det = CoupletDetector::load(
                &env,
                &manager.artifact_path(ModelArtifact::CoupletsDetector),
                config.threads,
            )?;
            (Some(layout_det), Some(couplet_det))
        } else {
            (None, None)
        };

        Ok(Self {
            inner,
            layout,
            couplets,
            env,
            config,
        })
    }

    /// Access the shared ONNX Runtime environment.
    pub fn ort_environment(&self) -> &Environment {
        &self.env
    }

    /// Active OCR engine configuration.
    pub fn config(&self) -> &OcrConfig {
        &self.config
    }

    /// Recognize a full scanned Arabic page image as raw RTL-ordered text lines.
    pub fn recognize_image(&mut self, image: &DynamicImage) -> Result<RecognizedPage> {
        self.recognize_image_indexed(0, image)
    }

    /// Recognize a full scanned Arabic page image with an explicit zero-based page index.
    pub fn recognize_image_indexed(
        &mut self,
        page_index: usize,
        image: &DynamicImage,
    ) -> Result<RecognizedPage> {
        let start = Instant::now();
        let page = self
            .inner
            .recognize_page(image)
            .map_err(|e| OcrError::Inference(e.to_string()))?;
        let elapsed_ms = start.elapsed().as_millis() as u64;

        Ok(RecognizedPage {
            page_index,
            width: page.width,
            height: page.height,
            rotation: page.rotation,
            lines: page.lines.into_iter().map(RecognizedLine::from).collect(),
            elapsed_ms,
        })
    }

    /// Recognize a scanned Arabic page image into a full [`StructuredPage`] AST.
    ///
    /// Runs `layout.onnx` + `couplets.onnx` when configured for [`PipelineMode::FullBook`],
    /// or geometric paragraph grouping in [`PipelineMode::FastLines`].
    pub fn recognize_structured_image(
        &mut self,
        page_index: usize,
        image: &DynamicImage,
    ) -> Result<StructuredPage> {
        let recognized = self.recognize_image_indexed(page_index, image)?;
        if let (Some(layout), Some(couplets)) = (self.layout.as_mut(), self.couplets.as_mut()) {
            analyze_full_book_page(recognized, image, layout, couplets)
        } else {
            Ok(build_fast_structured_page(recognized))
        }
    }

    /// Load an image from disk and run full-page Arabic OCR into raw lines.
    pub fn recognize_image_path(&mut self, path: &Path) -> Result<RecognizedPage> {
        let image = image::open(path)?;
        self.recognize_image(&image)
    }

    /// Load an image from disk and run full structured page analysis (`StructuredPage`).
    pub fn recognize_structured_path(&mut self, path: &Path) -> Result<StructuredPage> {
        let image = image::open(path)?;
        self.recognize_structured_image(0, &image)
    }

    /// Recognize a single pre-cropped Arabic text line image.
    pub fn recognize_line(&mut self, image: &DynamicImage) -> Result<RecognizedLine> {
        let rec = self
            .inner
            .recognize_line(image, waraqa::LineCrop::AutoSplit)
            .map_err(|e| OcrError::Inference(e.to_string()))?;

        Ok(RecognizedLine {
            bounds: crate::types::BoundingBox {
                x1: 0.0,
                y1: 0.0,
                x2: image.width() as f32,
                y2: image.height() as f32,
            },
            text: rec.text,
            visual: rec.visual,
            confidence: rec.confidence,
        })
    }

    /// Check which model artifacts are required for the current configuration.
    pub fn required_artifacts(&self) -> Vec<ModelArtifact> {
        ModelArtifact::required_for(self.config.variant, self.config.pipeline_mode)
    }
}
