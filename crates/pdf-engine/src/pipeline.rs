//! Bounded producer-consumer parallel PDF → Waraqa OCR + Layout pipeline with pause, cancel,
//! real-time progress reporting, and JSONL checkpointing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Instant;

use crossbeam_channel::{bounded, unbounded};
use image::DynamicImage;
use pdfium_render::prelude::PdfDocumentMetadataTagType;
use serde::{Deserialize, Serialize};
use waraqa_ocr_core::{Document, ModelManager, OcrConfig, OcrEngine, StructuredPage};

use crate::checkpoint::CheckpointStore;
use crate::error::{PdfError, Result};
use crate::locator::with_pdfium;
use crate::range::PageRange;
use crate::renderer::{PdfRenderConfig, SpreadSplitMode, render_loaded_page, split_rtl_spread};

/// Thread-safe handle allowing UI or CLI code to pause, resume, or cancel an active OCR job.
#[derive(Debug, Clone, Default)]
pub struct PipelineControl {
    cancelled: Arc<AtomicBool>,
    pause_state: Arc<(Mutex<bool>, Condvar)>,
}

impl PipelineControl {
    pub fn new() -> Self {
        Self::default()
    }

    /// Request graceful cancellation (wakes paused workers immediately).
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        let (lock, cvar) = &*self.pause_state;
        if let Ok(mut paused) = lock.lock() {
            *paused = false;
            cvar.notify_all();
        }
    }

    /// Pause processing between pages/items.
    pub fn pause(&self) {
        let (lock, _) = &*self.pause_state;
        if let Ok(mut paused) = lock.lock() {
            *paused = true;
        }
    }

    /// Resume a paused pipeline.
    pub fn resume(&self) {
        let (lock, cvar) = &*self.pause_state;
        if let Ok(mut paused) = lock.lock() {
            *paused = false;
            cvar.notify_all();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn is_paused(&self) -> bool {
        let (lock, _) = &*self.pause_state;
        lock.lock().map(|g| *g).unwrap_or(false)
    }

    /// Block while paused; returns `true` if cancelled (caller should exit promptly).
    pub fn wait_if_paused_or_cancelled(&self) -> bool {
        if self.is_cancelled() {
            return true;
        }
        let (lock, cvar) = &*self.pause_state;
        let Ok(mut paused) = lock.lock() else {
            return self.is_cancelled();
        };
        while *paused && !self.is_cancelled() {
            match cvar.wait(paused) {
                Ok(guard) => paused = guard,
                Err(_) => return true,
            }
        }
        self.is_cancelled()
    }
}

/// Full configuration for a PDF OCR job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfOcrJobConfig {
    pub render: PdfRenderConfig,
    pub ocr: OcrConfig,
    pub page_range: PageRange,
    /// Number of parallel OCR worker threads (default: 2, clamped to `1..=available_cores`).
    pub workers: usize,
    /// Optional JSONL checkpoint file path for resumable book processing.
    pub checkpoint_path: Option<PathBuf>,
    /// Optional explicit PDFium shared library path.
    pub pdfium_path: Option<PathBuf>,
    /// Optional explicit ONNX Runtime shared library path.
    pub ort_runtime_path: Option<PathBuf>,
}

impl Default for PdfOcrJobConfig {
    fn default() -> Self {
        let cores = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2);
        let workers = (cores / 2).clamp(1, 4);
        let threads_per_worker = (cores / workers).clamp(1, 2);
        Self {
            render: PdfRenderConfig::default(),
            ocr: OcrConfig {
                threads: threads_per_worker,
                ..OcrConfig::default()
            },
            page_range: PageRange::All,
            workers,
            checkpoint_path: None,
            pdfium_path: None,
            ort_runtime_path: None,
        }
    }
}

/// Live progress update emitted after each page completes (or is loaded from checkpoint).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineProgress {
    pub completed_pages: usize,
    pub total_pages: usize,
    pub last_completed_page: usize,
    pub elapsed_ms: u64,
    pub pages_per_minute: f64,
    pub eta_seconds: Option<f64>,
    pub resumed_from_checkpoint: bool,
}

/// Complete structured output of a PDF OCR job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfOcrResult {
    pub source_pdf: PathBuf,
    pub total_source_pages: usize,
    /// Unified Document AST containing all structured pages sorted by `page_index`.
    pub document: Document,
    pub elapsed_ms: u64,
    pub cancelled: bool,
    pub resumed_pages_count: usize,
}

impl PdfOcrResult {
    /// Concatenate all recognized pages into plain Arabic text, optionally with page dividers.
    pub fn full_text(&self, include_page_markers: bool) -> String {
        self.document.plain_text(include_page_markers)
    }

    /// Render the structured book as Markdown preserving headings, *matn*, poetry, and footnotes.
    pub fn to_markdown(&self, include_page_breaks: bool) -> String {
        self.document.to_markdown(include_page_breaks)
    }
}

struct PageWorkItem {
    output_page_index: usize,
    image: DynamicImage,
}

/// Run the parallel PDF → Waraqa OCR & Layout pipeline on `pdf_path`.
pub fn run_pdf_ocr<F>(
    pdf_path: &Path,
    model_manager: &ModelManager,
    config: &PdfOcrJobConfig,
    control: &PipelineControl,
    mut on_progress: F,
) -> Result<PdfOcrResult>
where
    F: FnMut(PipelineProgress),
{
    if !pdf_path.is_file() {
        return Err(PdfError::FileNotFound {
            path: pdf_path.to_path_buf(),
        });
    }

    let started = Instant::now();

    // 1. Verify required OCR (and layout/couplets when FullBook) models up front.
    model_manager.verify_required(config.ocr.variant, config.ocr.pipeline_mode)?;

    // 2. Inspect PDF metadata, page count, & compute exact planned work items.
    let pdfium_path = config.pdfium_path.clone();
    let (total_source_pages, doc_title, doc_author, page_plan) =
        with_pdfium(pdfium_path.as_deref(), |pdfium| {
            let doc = pdfium
                .load_pdf_from_file(pdf_path, None)
                .map_err(|e| PdfError::Pdfium(e.to_string()))?;
            let meta = doc.metadata();
            let title = meta
                .get(PdfDocumentMetadataTagType::Title)
                .map(|t| t.value().trim().to_string())
                .filter(|s| !s.is_empty());
            let author = meta
                .get(PdfDocumentMetadataTagType::Author)
                .map(|t| t.value().trim().to_string())
                .filter(|s| !s.is_empty());

            let total = doc.pages().len() as usize;
            let selected_indices = config.page_range.resolve_zero_based(total)?;

            let mut plan: Vec<(usize, usize, usize)> = Vec::with_capacity(selected_indices.len());
            let mut next_out_idx = 0usize;
            for src_idx in selected_indices {
                let page = doc
                    .pages()
                    .get(src_idx as i32)
                    .map_err(|e| PdfError::Pdfium(e.to_string()))?;
                let w = page.width().value;
                let h = page.height().value;
                let parts = match config.render.split_spreads {
                    SpreadSplitMode::Off => 1,
                    SpreadSplitMode::Always => 2,
                    SpreadSplitMode::Auto => {
                        if h > 0.0 && (w / h) >= 1.25 {
                            2
                        } else {
                            1
                        }
                    }
                };
                plan.push((src_idx, next_out_idx, parts));
                next_out_idx += parts;
            }
            Ok((total, title, author, (plan, next_out_idx)))
        })?;

    let (source_plan, total_output_pages) = page_plan;
    if total_output_pages == 0 {
        let elapsed_ms = started.elapsed().as_millis() as u64;
        return Ok(PdfOcrResult {
            source_pdf: pdf_path.to_path_buf(),
            total_source_pages,
            document: Document {
                title: doc_title,
                author: doc_author,
                source_path: Some(pdf_path.to_path_buf()),
                pages: Vec::new(),
                total_elapsed_ms: elapsed_ms,
            },
            elapsed_ms,
            cancelled: false,
            resumed_pages_count: 0,
        });
    }

    // 3. Load checkpoint if configured.
    let (mut checkpoint_store, mut completed_map): (
        Option<CheckpointStore>,
        HashMap<usize, StructuredPage>,
    ) = if let Some(cp_path) = &config.checkpoint_path {
        let (store, existing) = CheckpointStore::open_and_load(cp_path)?;
        (Some(store), existing)
    } else {
        (None, HashMap::new())
    };

    completed_map.retain(|&idx, _| idx < total_output_pages);
    let resumed_pages_count = completed_map.len();
    let skip_set: Arc<std::collections::HashSet<usize>> =
        Arc::new(completed_map.keys().copied().collect());

    if resumed_pages_count > 0 {
        on_progress(PipelineProgress {
            completed_pages: resumed_pages_count,
            total_pages: total_output_pages,
            last_completed_page: completed_map.keys().copied().max().unwrap_or(0),
            elapsed_ms: started.elapsed().as_millis() as u64,
            pages_per_minute: 0.0,
            eta_seconds: None,
            resumed_from_checkpoint: true,
        });
    }

    if resumed_pages_count >= total_output_pages {
        let mut pages: Vec<StructuredPage> = completed_map.into_values().collect();
        pages.sort_by_key(|p| p.page_index);
        let elapsed_ms = started.elapsed().as_millis() as u64;
        return Ok(PdfOcrResult {
            source_pdf: pdf_path.to_path_buf(),
            total_source_pages,
            document: Document {
                title: doc_title,
                author: doc_author,
                source_path: Some(pdf_path.to_path_buf()),
                pages,
                total_elapsed_ms: elapsed_ms,
            },
            elapsed_ms,
            cancelled: false,
            resumed_pages_count,
        });
    }

    // 4. Pre-initialize workers.
    let worker_count = config
        .workers
        .max(1)
        .min(total_output_pages - resumed_pages_count);
    let mut engines = Vec::with_capacity(worker_count);
    for _ in 0..worker_count {
        let engine = OcrEngine::load(
            model_manager,
            config.ort_runtime_path.as_deref(),
            config.ocr.clone(),
        )?;
        engines.push(engine);
    }

    let (work_tx, work_rx) = bounded::<PageWorkItem>(worker_count * 2);
    let (result_tx, result_rx) = unbounded::<Result<StructuredPage>>();

    // 5. Spawn PDFium producer thread.
    let producer_pdf = pdf_path.to_path_buf();
    let producer_render_cfg = config.render.clone();
    let producer_pdfium = config.pdfium_path.clone();
    let producer_control = control.clone();
    let producer_skip = Arc::clone(&skip_set);
    let producer_err_tx = result_tx.clone();

    let producer_handle = thread::spawn(move || {
        let res: Result<()> = with_pdfium(producer_pdfium.as_deref(), |pdfium| {
            let doc = pdfium
                .load_pdf_from_file(&producer_pdf, None)
                .map_err(|e| PdfError::Pdfium(e.to_string()))?;

            for (src_idx, first_out_idx, expected_parts) in source_plan {
                if producer_control.wait_if_paused_or_cancelled() {
                    break;
                }

                let all_cached = (0..expected_parts)
                    .all(|offset| producer_skip.contains(&(first_out_idx + offset)));
                if all_cached {
                    continue;
                }

                let page = doc
                    .pages()
                    .get(src_idx as i32)
                    .map_err(|e| PdfError::Pdfium(e.to_string()))?;
                let rendered = render_loaded_page(&page, &producer_render_cfg)?;
                let split_images = split_rtl_spread(rendered, producer_render_cfg.split_spreads);

                for (offset, img) in split_images.into_iter().enumerate() {
                    if producer_control.wait_if_paused_or_cancelled() {
                        return Ok(());
                    }
                    let out_idx = first_out_idx + offset;
                    if producer_skip.contains(&out_idx) {
                        continue;
                    }
                    if work_tx
                        .send(PageWorkItem {
                            output_page_index: out_idx,
                            image: img,
                        })
                        .is_err()
                    {
                        return Ok(());
                    }
                }
            }
            Ok(())
        });

        if let Err(e) = res {
            let _ = producer_err_tx.send(Err(e));
        }
        drop(work_tx);
    });

    // 6. Spawn parallel OCR + Layout worker threads.
    let mut worker_handles = Vec::with_capacity(worker_count);
    for mut engine in engines {
        let rx = work_rx.clone();
        let tx = result_tx.clone();
        let w_control = control.clone();
        worker_handles.push(thread::spawn(move || {
            for item in rx {
                if w_control.wait_if_paused_or_cancelled() {
                    break;
                }
                let page_res = engine
                    .recognize_structured_image(item.output_page_index, &item.image)
                    .map_err(PdfError::from);
                if tx.send(page_res).is_err() {
                    break;
                }
            }
        }));
    }
    drop(work_rx);
    drop(result_tx);

    // 7. Collect results, persist checkpoints, and stream live progress.
    let mut first_error: Option<PdfError> = None;
    let mut newly_completed: usize = 0;

    for msg in result_rx {
        match msg {
            Ok(page) => {
                let page_idx = page.page_index;
                if let Some(store) = checkpoint_store.as_mut()
                    && let Err(e) = store.append_page(&page)
                {
                    control.cancel();
                    first_error.get_or_insert(e);
                    break;
                }
                completed_map.insert(page_idx, page);
                newly_completed += 1;

                let elapsed_ms = started.elapsed().as_millis() as u64;
                let elapsed_secs = elapsed_ms as f64 / 1000.0;
                let pages_per_minute = if elapsed_secs > 0.05 {
                    (newly_completed as f64 / elapsed_secs) * 60.0
                } else {
                    0.0
                };
                let remaining = total_output_pages.saturating_sub(completed_map.len());
                let eta_seconds = if pages_per_minute > 0.0 {
                    Some((remaining as f64 / pages_per_minute) * 60.0)
                } else {
                    None
                };

                on_progress(PipelineProgress {
                    completed_pages: completed_map.len(),
                    total_pages: total_output_pages,
                    last_completed_page: page_idx,
                    elapsed_ms,
                    pages_per_minute,
                    eta_seconds,
                    resumed_from_checkpoint: false,
                });
            }
            Err(e) => {
                control.cancel();
                first_error.get_or_insert(e);
                break;
            }
        }
    }

    let _ = producer_handle.join();
    for handle in worker_handles {
        let _ = handle.join();
    }

    if let Some(err) = first_error {
        return Err(err);
    }

    let mut pages: Vec<StructuredPage> = completed_map.into_values().collect();
    pages.sort_by_key(|p| p.page_index);
    let elapsed_ms = started.elapsed().as_millis() as u64;

    Ok(PdfOcrResult {
        source_pdf: pdf_path.to_path_buf(),
        total_source_pages,
        document: Document {
            title: doc_title,
            author: doc_author,
            source_path: Some(pdf_path.to_path_buf()),
            pages,
            total_elapsed_ms: elapsed_ms,
        },
        elapsed_ms,
        cancelled: control.is_cancelled(),
        resumed_pages_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_control_pause_resume_and_cancel() {
        let ctrl = PipelineControl::new();
        assert!(!ctrl.is_paused());
        assert!(!ctrl.is_cancelled());

        ctrl.pause();
        assert!(ctrl.is_paused());

        let ctrl_clone = ctrl.clone();
        let t = thread::spawn(move || ctrl_clone.wait_if_paused_or_cancelled());
        thread::sleep(std::time::Duration::from_millis(30));
        ctrl.resume();
        assert!(!t.join().unwrap());

        ctrl.pause();
        let ctrl_clone2 = ctrl.clone();
        let t2 = thread::spawn(move || ctrl_clone2.wait_if_paused_or_cancelled());
        thread::sleep(std::time::Duration::from_millis(30));
        ctrl.cancel();
        assert!(t2.join().unwrap());
    }
}
