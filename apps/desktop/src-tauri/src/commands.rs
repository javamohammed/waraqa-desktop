use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::Engine as _;
use image::ImageFormat;
use serde::{Deserialize, Serialize};
use tauri::{Emitter, State};
use waraqa_exporters::{ExportOptions, ExportedFile, OutputFormat, export_many, supported_formats};
use waraqa_ocr_core::{
    ALL_ARTIFACTS, AnnotatedLine, ArtifactStatus, BlockKind, BoundingBox, Document,
    DownloadProgress, LayoutBlock, ModelArtifact, ModelManager, ModelVariant, OcrConfig, OcrEngine,
    PipelineMode, RecognizedLine, SemanticRole, StructuredPage, locate_runtime_library,
};
use waraqa_pdf_engine::{
    PageRange, PdfOcrJobConfig, PdfRenderConfig, PipelineControl, PipelineProgress,
    SpreadSplitMode, inspect_pdf, locate_pdfium_library, render_pdf_thumbnail, run_pdf_ocr,
};

pub struct AppState {
    active_control: Mutex<Option<PipelineControl>>,
    documents: Mutex<HashMap<String, Document>>,
    native_libs_dir: Option<PathBuf>,
}

impl AppState {
    pub fn new(native_libs_dir: Option<PathBuf>) -> Self {
        Self {
            active_control: Mutex::new(None),
            documents: Mutex::new(HashMap::new()),
            native_libs_dir,
        }
    }

    pub fn ort_override(&self) -> Option<PathBuf> {
        let dir = self.native_libs_dir.as_ref()?;
        let candidate = dir.join(waraqa_ocr_core::library_filename());
        candidate.is_file().then_some(candidate)
    }

    pub fn pdfium_override(&self) -> Option<PathBuf> {
        let dir = self.native_libs_dir.as_ref()?;
        let candidate = dir.join(waraqa_pdf_engine::pdfium_library_filename());
        candidate.is_file().then_some(candidate)
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new(None)
    }
}

#[derive(Debug, Serialize)]
pub struct FormatDescriptor {
    pub id: &'static str,
    pub extension: &'static str,
    pub label_ar: &'static str,
}

#[derive(Debug, Serialize)]
pub struct SystemStatus {
    pub app_name: &'static str,
    pub version: &'static str,
    pub ocr_core: &'static str,
    pub pdf_engine: &'static str,
    pub formats: Vec<FormatDescriptor>,
    pub models_dir: String,
    pub ort_found: bool,
    pub ort_path: Option<String>,
    pub pdfium_found: bool,
    pub pdfium_path: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct FileInspection {
    pub path: String,
    pub file_name: String,
    pub is_pdf: bool,
    pub file_size_bytes: u64,
    pub page_count: usize,
    pub title: Option<String>,
    pub author: Option<String>,
    pub preview_data_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DocumentJobRequest {
    pub job_id: String,
    pub file_path: String,
    pub pages: String,
    pub dpi: u16,
    pub variant: String,
    pub pipeline_mode: String,
    pub split_spreads: String,
    pub workers: usize,
    pub auto_orient: bool,
    pub use_checkpoint: bool,
    pub auto_export_formats: Vec<String>,
    pub output_dir: Option<String>,
    pub include_page_breaks: bool,
    pub include_headers_footers: bool,
}

#[derive(Debug, Serialize)]
pub struct PageSummaryDto {
    pub page_index: usize,
    pub width: u32,
    pub height: u32,
    pub rotation: u16,
    pub elapsed_ms: u64,
    pub lines_count: usize,
    pub regions_count: usize,
    pub blocks_count: usize,
    pub mean_confidence: f32,
    pub plain_text: String,
    pub markdown: String,
    pub role_counts: HashMap<String, usize>,
}

#[derive(Debug, Serialize)]
pub struct DocumentJobResponse {
    pub job_id: String,
    pub file_path: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub total_source_pages: usize,
    pub elapsed_ms: u64,
    pub cancelled: bool,
    pub resumed_pages_count: usize,
    pub pages: Vec<PageSummaryDto>,
    pub exported_files: Vec<ExportedFile>,
}

#[derive(Debug, Deserialize)]
pub struct ExportJobRequest {
    pub job_id: String,
    pub formats: Vec<String>,
    pub output_dir: String,
    pub base_name: String,
    pub include_page_breaks: bool,
    pub include_headers_footers: bool,
    pub book_title: Option<String>,
    pub book_author: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ImportModelsResult {
    pub imported: Vec<String>,
    pub status: Vec<ArtifactStatus>,
}

fn encode_image_data_url(img: &image::DynamicImage, max_w: u32, max_h: u32) -> Option<String> {
    let thumb = img.thumbnail(max_w, max_h);
    let mut bytes = Vec::new();
    thumb
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .ok()?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:image/png;base64,{b64}"))
}

fn is_pdf_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

fn parse_spread_mode(s: &str) -> Result<SpreadSplitMode, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "off" => Ok(SpreadSplitMode::Off),
        "auto" => Ok(SpreadSplitMode::Auto),
        "always" => Ok(SpreadSplitMode::Always),
        other => Err(format!("وضع فصل الصفحات غير صالح: {other}")),
    }
}

fn parse_pipeline_mode(s: &str) -> Result<PipelineMode, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "fast" | "fast-lines" => Ok(PipelineMode::FastLines),
        "full" | "full-book" => Ok(PipelineMode::FullBook),
        other => Err(format!("وضع التحليل غير صالح: {other}")),
    }
}

fn parse_artifact_id(id: &str) -> Result<ModelArtifact, String> {
    match id.trim().to_ascii_lowercase().as_str() {
        "reader-v1-fp16" | "v1" | "v1.onnx" => Ok(ModelArtifact::ReaderV1Fp16),
        "reader-v1-int8" | "v1-int8" | "v1-int8.onnx" => Ok(ModelArtifact::ReaderV1Int8),
        "lines-detector" | "lines" | "lines.onnx" => Ok(ModelArtifact::LinesDetector),
        "layout-detector" | "layout" | "layout.onnx" => Ok(ModelArtifact::LayoutDetector),
        "couplets-detector" | "couplets" | "couplets.onnx" => Ok(ModelArtifact::CoupletsDetector),
        "tables-detector" | "tables" | "tables.onnx" => Ok(ModelArtifact::TablesDetector),
        "english-reader" | "english" | "english.onnx" => Ok(ModelArtifact::EnglishReader),
        other => Err(format!("ملف نموذج غير معروف: {other}")),
    }
}

fn summarize_page(page: &StructuredPage) -> PageSummaryDto {
    let mut role_counts: HashMap<String, usize> = HashMap::new();
    for block in &page.blocks {
        *role_counts
            .entry(block.role().as_str().to_string())
            .or_insert(0) += 1;
    }

    PageSummaryDto {
        page_index: page.page_index,
        width: page.width,
        height: page.height,
        rotation: page.rotation,
        elapsed_ms: page.elapsed_ms,
        lines_count: page.lines.len(),
        regions_count: page.regions.len(),
        blocks_count: page.blocks.len(),
        mean_confidence: page.mean_confidence(),
        plain_text: page.plain_text(),
        markdown: page.to_markdown(),
        role_counts,
    }
}

#[tauri::command]
pub fn get_system_status(state: State<'_, AppState>) -> SystemStatus {
    let manager = ModelManager::with_default_dir();
    let ort_hint = state.ort_override();
    let pdfium_hint = state.pdfium_override();
    let ort = locate_runtime_library(ort_hint.as_deref()).ok();
    let pdfium = locate_pdfium_library(pdfium_hint.as_deref()).ok();
    let formats = supported_formats()
        .iter()
        .map(|f| FormatDescriptor {
            id: f.as_str(),
            extension: f.extension(),
            label_ar: f.label_ar(),
        })
        .collect();

    SystemStatus {
        app_name: "ورقة",
        version: env!("CARGO_PKG_VERSION"),
        ocr_core: waraqa_ocr_core::engine_info(),
        pdf_engine: waraqa_pdf_engine::pdf_engine_info(),
        formats,
        models_dir: manager.models_dir().display().to_string(),
        ort_found: ort.is_some(),
        ort_path: ort.map(|p| p.display().to_string()),
        pdfium_found: pdfium.is_some(),
        pdfium_path: pdfium.map(|p| p.display().to_string()),
    }
}

#[tauri::command]
pub fn get_models_status() -> Vec<ArtifactStatus> {
    ModelManager::with_default_dir().list_status()
}

#[tauri::command]
pub async fn download_model_artifacts(
    app: tauri::AppHandle,
    artifacts: Vec<String>,
) -> Result<Vec<ArtifactStatus>, String> {
    let parsed: Vec<ModelArtifact> = if artifacts.iter().any(|s| s.eq_ignore_ascii_case("all")) {
        ALL_ARTIFACTS.iter().map(|s| s.artifact).collect()
    } else {
        artifacts
            .iter()
            .map(|id| parse_artifact_id(id))
            .collect::<Result<Vec<_>, _>>()?
    };

    tauri::async_runtime::spawn_blocking(move || {
        let manager = ModelManager::with_default_dir();
        manager
            .ensure_artifacts(&parsed, |progress: DownloadProgress| {
                let _ = app.emit("model-download-progress", progress);
            })
            .map_err(|e| e.to_string())?;
        Ok(manager.list_status())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn import_models_from_dir(source_dir: String) -> Result<ImportModelsResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let manager = ModelManager::with_default_dir();
        let imported = manager
            .import_local_dir(Path::new(&source_dir))
            .map_err(|e| e.to_string())?;
        Ok(ImportModelsResult {
            imported: imported
                .into_iter()
                .map(|a| a.spec().filename.to_string())
                .collect(),
            status: manager.list_status(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn inspect_input_file(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<FileInspection, String> {
    let pdfium_hint = state.pdfium_override();
    tauri::async_runtime::spawn_blocking(move || {
        let path = PathBuf::from(&file_path);
        if !path.is_file() {
            return Err(format!("الملف غير موجود: {file_path}"));
        }
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| file_path.clone());
        let file_size_bytes = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();

        if is_pdf_path(&path) {
            let meta = inspect_pdf(&path, pdfium_hint.as_deref()).map_err(|e| e.to_string())?;
            let preview_data_url = if meta.page_count > 0 {
                render_pdf_thumbnail(&path, 0, 720, pdfium_hint.as_deref())
                    .ok()
                    .and_then(|img| encode_image_data_url(&img, 720, 1024))
            } else {
                None
            };
            Ok(FileInspection {
                path: file_path,
                file_name,
                is_pdf: true,
                file_size_bytes,
                page_count: meta.page_count,
                title: meta.title,
                author: meta.author,
                preview_data_url,
            })
        } else {
            let img = image::open(&path).map_err(|e| format!("تعذر فتح الصورة: {e}"))?;
            let preview_data_url = encode_image_data_url(&img, 720, 1024);
            Ok(FileInspection {
                path: file_path,
                file_name,
                is_pdf: false,
                file_size_bytes,
                page_count: 1,
                title: None,
                author: None,
                preview_data_url,
            })
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_page_preview(
    state: State<'_, AppState>,
    file_path: String,
    page_index: usize,
) -> Result<Option<String>, String> {
    let pdfium_hint = state.pdfium_override();
    tauri::async_runtime::spawn_blocking(move || {
        let path = PathBuf::from(&file_path);
        if is_pdf_path(&path) {
            let img = render_pdf_thumbnail(&path, page_index, 920, pdfium_hint.as_deref())
                .map_err(|e| e.to_string())?;
            Ok(encode_image_data_url(&img, 920, 1280))
        } else {
            let img = image::open(&path).map_err(|e| e.to_string())?;
            Ok(encode_image_data_url(&img, 920, 1280))
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn run_document_job(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    request: DocumentJobRequest,
) -> Result<DocumentJobResponse, String> {
    let control = PipelineControl::new();
    {
        let mut guard = state
            .active_control
            .lock()
            .map_err(|_| "تعذر قفل حالة المعالجة".to_string())?;
        if let Some(prev) = guard.replace(control.clone()) {
            prev.cancel();
        }
    }

    let variant: ModelVariant = request
        .variant
        .parse()
        .map_err(|e: waraqa_ocr_core::OcrError| e.to_string())?;
    let pipeline_mode = parse_pipeline_mode(&request.pipeline_mode)?;
    let split_spreads = parse_spread_mode(&request.split_spreads)?;
    let page_range = PageRange::parse(&request.pages).map_err(|e| e.to_string())?;
    let auto_formats: Vec<OutputFormat> = request
        .auto_export_formats
        .iter()
        .map(|s| s.parse::<OutputFormat>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let output_dir_str = request
        .output_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "اختيار مجلد حفظ المخرجات إجباري قبل بدء التحويل".to_string())?
        .to_string();

    let path = PathBuf::from(&request.file_path);
    let job_id = request.job_id.clone();
    let ort_hint = state.ort_override();
    let pdfium_hint = state.pdfium_override();

    struct JobRunOutcome {
        doc: Document,
        total_source_pages: usize,
        elapsed_ms: u64,
        cancelled: bool,
        resumed_pages_count: usize,
        exported_files: Vec<ExportedFile>,
    }

    let outcome = tauri::async_runtime::spawn_blocking(move || -> Result<JobRunOutcome, String> {
        let manager = ModelManager::with_default_dir();

        let (doc, total_source_pages, elapsed_ms, cancelled, resumed_pages_count) =
            if is_pdf_path(&path) {
                let checkpoint_path = if request.use_checkpoint {
                    let cp_dir = manager.models_dir().join("checkpoints");
                    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("book");
                    Some(cp_dir.join(format!("{stem}.{}.jsonl", pipeline_mode_tag(pipeline_mode))))
                } else {
                    None
                };

                let mut job = PdfOcrJobConfig {
                    render: PdfRenderConfig {
                        dpi: request.dpi.clamp(72, 600),
                        split_spreads,
                        ..PdfRenderConfig::default()
                    },
                    page_range,
                    workers: request.workers.clamp(1, 8),
                    checkpoint_path,
                    pdfium_path: pdfium_hint.clone(),
                    ort_runtime_path: ort_hint.clone(),
                    ..PdfOcrJobConfig::default()
                };
                job.ocr.variant = variant;
                job.ocr.pipeline_mode = pipeline_mode;
                job.ocr.auto_orient = request.auto_orient;

                let result = run_pdf_ocr(&path, &manager, &job, &control, |p: PipelineProgress| {
                    let _ = app.emit("ocr-progress", p);
                })
                .map_err(|e| e.to_string())?;

                (
                    result.document,
                    result.total_source_pages,
                    result.elapsed_ms,
                    result.cancelled,
                    result.resumed_pages_count,
                )
            } else {
                let config = OcrConfig {
                    variant,
                    pipeline_mode,
                    auto_orient: request.auto_orient,
                    ..OcrConfig::default()
                };
                let mut engine = OcrEngine::load(&manager, ort_hint.as_deref(), config)
                    .map_err(|e| e.to_string())?;
                let page = engine
                    .recognize_structured_path(&path)
                    .map_err(|e| e.to_string())?;
                let elapsed_ms = page.elapsed_ms;
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(ToString::to_string);
                let _ = app.emit(
                    "ocr-progress",
                    PipelineProgress {
                        completed_pages: 1,
                        total_pages: 1,
                        last_completed_page: 0,
                        elapsed_ms,
                        pages_per_minute: if elapsed_ms > 0 {
                            60_000.0 / elapsed_ms as f64
                        } else {
                            0.0
                        },
                        eta_seconds: Some(0.0),
                        resumed_from_checkpoint: false,
                    },
                );
                let doc = Document {
                    title: stem,
                    author: None,
                    source_path: Some(path.clone()),
                    pages: vec![page],
                    total_elapsed_ms: elapsed_ms,
                };
                (doc, 1, elapsed_ms, false, 0)
            };

        let exported_files = if !cancelled && !auto_formats.is_empty() {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("waraqa-book");
            let export_opts = ExportOptions {
                include_page_breaks: request.include_page_breaks,
                include_headers_footers: request.include_headers_footers,
                pdfium_path: pdfium_hint.clone(),
                ..ExportOptions::default()
            };
            export_many(
                &doc,
                &auto_formats,
                Path::new(&output_dir_str),
                stem,
                &export_opts,
            )
            .map_err(|e| e.to_string())?
        } else {
            Vec::new()
        };

        Ok(JobRunOutcome {
            doc,
            total_source_pages,
            elapsed_ms,
            cancelled,
            resumed_pages_count,
            exported_files,
        })
    })
    .await
    .map_err(|e| e.to_string())?;

    if let Ok(mut guard) = state.active_control.lock() {
        *guard = None;
    }

    let JobRunOutcome {
        doc,
        total_source_pages,
        elapsed_ms,
        cancelled,
        resumed_pages_count,
        exported_files,
    } = outcome?;

    let pages: Vec<PageSummaryDto> = doc.pages.iter().map(summarize_page).collect();
    let title = doc.title.clone();
    let author = doc.author.clone();

    if let Ok(mut docs) = state.documents.lock() {
        docs.insert(job_id.clone(), doc);
    }

    Ok(DocumentJobResponse {
        job_id,
        file_path: request.file_path,
        title,
        author,
        total_source_pages,
        elapsed_ms,
        cancelled,
        resumed_pages_count,
        pages,
        exported_files,
    })
}

fn pipeline_mode_tag(mode: PipelineMode) -> &'static str {
    match mode {
        PipelineMode::FullBook => "full",
        PipelineMode::FastLines => "fast",
    }
}

/// Apply manual Arabic text edits made in the Side-by-Side Reviewer directly into the stored
/// [`Document`] AST so subsequent multi-format exports reflect the user's corrections.
#[tauri::command]
pub fn update_page_text(
    state: State<'_, AppState>,
    job_id: String,
    page_index: usize,
    new_text: String,
) -> Result<PageSummaryDto, String> {
    let mut docs = state
        .documents
        .lock()
        .map_err(|_| "تعذر الوصول إلى ذاكرة الوثائق".to_string())?;
    let doc = docs
        .get_mut(&job_id)
        .ok_or_else(|| "لم يتم العثور على الوثيقة المطلوبة في الذاكرة".to_string())?;
    let page = doc
        .pages
        .iter_mut()
        .find(|p| p.page_index == page_index)
        .ok_or_else(|| "الصفحة المطلوبة غير موجودة".to_string())?;

    let paragraphs: Vec<&str> = new_text
        .split("\n\n")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();

    let page_w = page.width.max(1) as f32;
    let page_h = page.height.max(1) as f32;

    // Rebuild blocks cleanly from edited paragraphs while keeping original line bounding boxes
    // when line counts still match (preserving Searchable PDF box alignment!).
    let edited_lines: Vec<&str> = new_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();

    if edited_lines.len() == page.lines.len() {
        for (annotated, updated) in page.lines.iter_mut().zip(edited_lines.iter()) {
            annotated.line.text = (*updated).to_string();
            // Clear stale visual order so Searchable PDF recomputes visual BiDi from edited text.
            annotated.line.visual.clear();
        }
    } else {
        let step_y = page_h / edited_lines.len().max(1) as f32;
        page.lines = edited_lines
            .iter()
            .enumerate()
            .map(|(idx, &line_txt)| AnnotatedLine {
                line: RecognizedLine {
                    bounds: BoundingBox {
                        x1: page_w * 0.08,
                        y1: idx as f32 * step_y,
                        x2: page_w * 0.92,
                        y2: ((idx + 1) as f32 * step_y).min(page_h),
                    },
                    text: line_txt.to_string(),
                    visual: String::new(),
                    confidence: 1.0,
                },
                role: SemanticRole::Body,
            })
            .collect();
    }

    let step_block_y = page_h / paragraphs.len().max(1) as f32;
    page.blocks = paragraphs
        .iter()
        .enumerate()
        .map(|(i, &para)| {
            let bounds = BoundingBox {
                x1: page_w * 0.08,
                y1: i as f32 * step_block_y,
                x2: page_w * 0.92,
                y2: ((i + 1) as f32 * step_block_y).min(page_h),
            };
            LayoutBlock {
                kind: BlockKind::Paragraph {
                    role: SemanticRole::Body,
                    text: para.to_string(),
                    lines: Vec::new(),
                },
                bounds,
            }
        })
        .collect();

    Ok(summarize_page(page))
}

#[tauri::command]
pub async fn export_job_document(
    state: State<'_, AppState>,
    request: ExportJobRequest,
) -> Result<Vec<ExportedFile>, String> {
    let doc_clone = {
        let docs = state
            .documents
            .lock()
            .map_err(|_| "تعذر الوصول إلى ذاكرة الوثائق".to_string())?;
        docs.get(&request.job_id)
            .cloned()
            .ok_or_else(|| "الوثيقة غير متوفرة للتصدير".to_string())?
    };

    let formats: Vec<OutputFormat> = request
        .formats
        .iter()
        .map(|s| s.parse::<OutputFormat>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    if formats.is_empty() {
        return Err("يرجى اختيار صيغة تصدير واحدة على الأقل".to_string());
    }

    let pdfium_hint = state.pdfium_override();
    tauri::async_runtime::spawn_blocking(move || {
        let opts = ExportOptions {
            include_page_breaks: request.include_page_breaks,
            include_headers_footers: request.include_headers_footers,
            book_title: request.book_title,
            book_author: request.book_author,
            pdfium_path: pdfium_hint,
            ..ExportOptions::default()
        };
        export_many(
            &doc_clone,
            &formats,
            Path::new(&request.output_dir),
            &request.base_name,
            &opts,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn remove_job_document(state: State<'_, AppState>, job_id: String) -> Result<bool, String> {
    let mut docs = state
        .documents
        .lock()
        .map_err(|_| "تعذر الوصول إلى ذاكرة الوثائق".to_string())?;
    Ok(docs.remove(&job_id).is_some())
}

#[tauri::command]
pub fn control_ocr_job(state: State<'_, AppState>, action: String) -> Result<bool, String> {
    let guard = state
        .active_control
        .lock()
        .map_err(|_| "تعذر قفل حالة المعالجة".to_string())?;
    let Some(ctrl) = guard.as_ref() else {
        return Ok(false);
    };
    match action.as_str() {
        "pause" => ctrl.pause(),
        "resume" => ctrl.resume(),
        "cancel" => ctrl.cancel(),
        other => return Err(format!("أمر تحكم غير معروف: {other}")),
    }
    Ok(true)
}

#[tauri::command]
pub fn open_output_folder(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    let target = if p.is_file() {
        p.parent().map(Path::to_path_buf).unwrap_or(p)
    } else {
        p
    };
    if !target.exists() {
        return Err(format!("المجلد غير موجود: {}", target.display()));
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
