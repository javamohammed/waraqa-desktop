//! Command-line interface for Waraqa (ورقة) Arabic OCR & Multi-Format Export.

use std::io::{self, Write};
use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};
use waraqa_exporters::{ExportOptions, OutputFormat, export_many, supported_formats};
use waraqa_ocr_core::{
    ALL_ARTIFACTS, Document, ModelArtifact, ModelManager, ModelVariant, OcrConfig, OcrEngine,
    PipelineMode, locate_runtime_library,
};
use waraqa_pdf_engine::{
    PageRange, PdfOcrJobConfig, PdfRenderConfig, PipelineControl, SpreadSplitMode, inspect_pdf,
    locate_pdfium_library, run_pdf_ocr,
};

#[derive(Debug, Parser)]
#[command(
    name = "waraqa-cli",
    version,
    about = "ورقة (Waraqa) — أداة التعرف الضوئي على الكتب العربية المصورة وتصديرها بصيغ متعددة"
)]
struct Cli {
    /// Custom directory for cached Waraqa ONNX models.
    #[arg(long, global = true)]
    models_dir: Option<PathBuf>,

    /// Explicit path to ONNX Runtime shared library (onnxruntime.dll / libonnxruntime.so).
    #[arg(long, global = true)]
    runtime: Option<PathBuf>,

    /// Explicit path to PDFium shared library (pdfium.dll / libpdfium.so).
    #[arg(long, global = true)]
    pdfium: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Show system, runtime, and workspace diagnostics.
    Info,
    /// Manage Waraqa ONNX models (status, download, offline import).
    Models {
        #[command(subcommand)]
        action: ModelCommands,
    },
    /// Inspect metadata and page dimensions of a PDF file via PDFium.
    PdfInfo {
        /// Path to the PDF file.
        pdf: PathBuf,
    },
    /// Run Waraqa OCR (and optional full book layout analysis) on a single scanned Arabic page image.
    OcrImage {
        /// Path to the input image (PNG, JPEG, TIFF, WebP, BMP).
        image: PathBuf,
        /// Recognition model variant: `v1` (FP16) or `v1-int8` (INT8).
        #[arg(long, default_value = "v1")]
        variant: String,
        /// Pipeline mode: `fast` (lines only) or `full` (layout.onnx + couplets.onnx).
        #[arg(long, default_value = "fast")]
        mode: String,
        /// CPU threads per ONNX session.
        #[arg(long)]
        threads: Option<usize>,
        /// Disable automatic 90°/270° page orientation correction.
        #[arg(long)]
        no_auto_orient: bool,
        /// Output structured Markdown instead of plain Arabic text.
        #[arg(long)]
        markdown: bool,
        /// Output full structured JSON Document AST instead of plain Arabic text.
        #[arg(long)]
        json: bool,
        /// Optional path to write single output UTF-8 file.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Export multiple formats (comma-separated, e.g. `all` or `md,docx,epub,html,searchable-pdf`).
        #[arg(long)]
        formats: Option<String>,
        /// Target output directory when `--formats` is used.
        #[arg(long)]
        out_dir: Option<PathBuf>,
    },
    /// Run parallel Waraqa OCR (and optional full book layout analysis) on a scanned Arabic PDF file.
    OcrPdf {
        /// Path to the input scanned PDF file.
        pdf: PathBuf,
        /// 1-based page range, e.g. `1-10, 15, 20-25` or `all`.
        #[arg(long, default_value = "all")]
        pages: String,
        /// Target rasterization DPI (72..=600).
        #[arg(long, default_value_t = 250)]
        dpi: u16,
        /// Two-page spread splitting mode: `off`, `auto`, or `always` (Arabic RTL order).
        #[arg(long, default_value = "off")]
        split_spreads: String,
        /// Recognition model variant: `v1` (FP16) or `v1-int8` (INT8).
        #[arg(long, default_value = "v1")]
        variant: String,
        /// Pipeline mode: `fast` (lines only) or `full` (layout.onnx + couplets.onnx).
        #[arg(long, default_value = "fast")]
        mode: String,
        /// Number of parallel OCR worker threads.
        #[arg(long)]
        workers: Option<usize>,
        /// CPU threads per ONNX worker session.
        #[arg(long)]
        threads: Option<usize>,
        /// Disable automatic 90°/270° page orientation correction.
        #[arg(long)]
        no_auto_orient: bool,
        /// Optional JSONL checkpoint path for resumable processing.
        #[arg(long)]
        checkpoint: Option<PathBuf>,
        /// Include page markers in text/Markdown/HTML/DOCX/EPUB output.
        #[arg(long)]
        page_breaks: bool,
        /// Output structured Markdown instead of plain Arabic text.
        #[arg(long)]
        markdown: bool,
        /// Output full structured JSON Document AST instead of plain Arabic text.
        #[arg(long)]
        json: bool,
        /// Optional path to write single output UTF-8 file.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Export multiple formats (comma-separated, e.g. `all` or `txt,md,html,docx,epub,searchable-pdf,json,jsonl`).
        #[arg(long)]
        formats: Option<String>,
        /// Target output directory when `--formats` is used.
        #[arg(long)]
        out_dir: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
enum ModelCommands {
    /// Display local installation status for all Waraqa ONNX artifacts.
    Status,
    /// Download and SHA-256 verify Waraqa ONNX models from Hugging Face.
    Download {
        /// Recognition model variant: `v1` or `v1-int8`.
        #[arg(long, default_value = "v1")]
        variant: String,
        /// Pipeline mode to provision: `fast` (reader + lines) or `full` (+ layout + couplets).
        #[arg(long, default_value = "fast")]
        mode: String,
        /// Download all 7 artifacts (including tables and English reader).
        #[arg(long)]
        all: bool,
    },
    /// Import local `.onnx` files offline from a directory with SHA-256 verification.
    Import {
        /// Local directory containing `.onnx` files (or `models/` and `book/` subdirectories).
        source_dir: PathBuf,
    },
}

fn make_manager(models_dir: Option<PathBuf>) -> ModelManager {
    match models_dir {
        Some(dir) => ModelManager::new(dir),
        None => ModelManager::with_default_dir(),
    }
}

fn format_mb(bytes: u64) -> String {
    format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
}

fn parse_spread_mode(s: &str) -> Result<SpreadSplitMode> {
    match s.trim().to_ascii_lowercase().as_str() {
        "off" | "none" | "false" => Ok(SpreadSplitMode::Off),
        "auto" => Ok(SpreadSplitMode::Auto),
        "always" | "on" | "true" => Ok(SpreadSplitMode::Always),
        other => {
            anyhow::bail!("invalid split-spreads mode '{other}'; expected off, auto, or always")
        }
    }
}

fn parse_pipeline_mode(s: &str) -> Result<PipelineMode> {
    match s.trim().to_ascii_lowercase().as_str() {
        "fast" | "fast-lines" | "lines" => Ok(PipelineMode::FastLines),
        "full" | "full-book" | "book" => Ok(PipelineMode::FullBook),
        other => anyhow::bail!("invalid mode '{other}'; expected 'fast' or 'full'"),
    }
}

fn parse_formats(spec: &str) -> Result<Vec<OutputFormat>> {
    let trimmed = spec.trim();
    if trimmed.eq_ignore_ascii_case("all") {
        return Ok(supported_formats().to_vec());
    }
    let mut out = Vec::new();
    for part in trimmed.split([',', '،']) {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        let fmt: OutputFormat = token.parse()?;
        if !out.contains(&fmt) {
            out.push(fmt);
        }
    }
    if out.is_empty() {
        anyhow::bail!("no export formats specified");
    }
    Ok(out)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let manager = make_manager(cli.models_dir);

    match cli.command {
        Commands::Info => {
            println!("ورقة (Waraqa) CLI — v{}", env!("CARGO_PKG_VERSION"));
            println!("  OCR Core    : {}", waraqa_ocr_core::engine_info());
            println!("  PDF Engine  : {}", waraqa_pdf_engine::pdf_engine_info());
            println!(
                "  Exporters   : {} formats ready ({})",
                supported_formats().len(),
                supported_formats()
                    .iter()
                    .map(|f| f.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            println!("  Models Dir  : {}", manager.models_dir().display());
            match locate_runtime_library(cli.runtime.as_deref()) {
                Ok(path) => println!("  ONNX Runtime: {}", path.display()),
                Err(e) => println!("  ONNX Runtime: NOT FOUND ({e})"),
            }
            match locate_pdfium_library(cli.pdfium.as_deref()) {
                Ok(path) => println!("  PDFium      : {}", path.display()),
                Err(e) => println!("  PDFium      : NOT FOUND ({e})"),
            }
        }
        Commands::Models { action } => match action {
            ModelCommands::Status => {
                println!("Models directory: {}", manager.models_dir().display());
                println!("{:<16} {:<10} {:<12} DESCRIPTION", "FILE", "SIZE", "STATUS");
                for st in manager.list_status() {
                    let status = if st.verified_size {
                        "INSTALLED"
                    } else if st.installed {
                        "SIZE_MISMATCH"
                    } else {
                        "MISSING"
                    };
                    println!(
                        "{:<16} {:<10} {:<12} {}",
                        st.filename,
                        format_mb(st.expected_bytes),
                        status,
                        st.label_ar
                    );
                }
            }
            ModelCommands::Download { variant, mode, all } => {
                let artifacts: Vec<ModelArtifact> = if all {
                    ALL_ARTIFACTS.iter().map(|s| s.artifact).collect()
                } else {
                    let v: ModelVariant = variant.parse()?;
                    let m = parse_pipeline_mode(&mode)?;
                    ModelArtifact::required_for(v, m)
                };

                let mut last_percent: i32 = -1;
                let mut current_file = String::new();
                manager.ensure_artifacts(&artifacts, |p| {
                    if p.filename != current_file {
                        if !current_file.is_empty() {
                            println!();
                        }
                        current_file = p.filename.clone();
                        last_percent = -1;
                    }
                    let pct = p.percent() as i32;
                    if pct != last_percent && (pct % 10 == 0 || pct == 100) {
                        last_percent = pct;
                        print!(
                            "\r  {:<16} {:>3}% ({} / {})",
                            p.filename,
                            pct,
                            format_mb(p.downloaded_bytes),
                            format_mb(p.total_bytes)
                        );
                        let _ = io::stdout().flush();
                    }
                })?;
                println!("\nAll requested models verified and ready.");
            }
            ModelCommands::Import { source_dir } => {
                let imported = manager.import_local_dir(&source_dir)?;
                if imported.is_empty() {
                    println!(
                        "No recognized Waraqa `.onnx` files found in {}",
                        source_dir.display()
                    );
                } else {
                    println!("Verified and imported {} model(s):", imported.len());
                    for a in imported {
                        println!("  - {}", a.spec().filename);
                    }
                }
            }
        },
        Commands::PdfInfo { pdf } => {
            let meta = inspect_pdf(&pdf, cli.pdfium.as_deref())?;
            println!("File       : {}", meta.file_path.display());
            println!("Size       : {}", format_mb(meta.file_size_bytes));
            println!("Pages      : {}", meta.page_count);
            if let Some(t) = meta.title {
                println!("Title      : {t}");
            }
            if let Some(a) = meta.author {
                println!("Author     : {a}");
            }
            if let Some(first) = meta.pages.first() {
                println!(
                    "Page 1 Size: {:.1} x {:.1} pt",
                    first.width_pt, first.height_pt
                );
            }
        }
        Commands::OcrImage {
            image,
            variant,
            mode,
            threads,
            no_auto_orient,
            markdown,
            json,
            output,
            formats,
            out_dir,
        } => {
            let v: ModelVariant = variant.parse()?;
            let pipeline_mode = parse_pipeline_mode(&mode)?;
            let mut config = OcrConfig {
                variant: v,
                pipeline_mode,
                auto_orient: !no_auto_orient,
                ..OcrConfig::default()
            };
            if let Some(t) = threads {
                config.threads = t;
            }

            let mut engine = OcrEngine::load(&manager, cli.runtime.as_deref(), config)?;
            let page = engine.recognize_structured_path(&image)?;

            if let Some(fmt_spec) = formats {
                let fmt_list = parse_formats(&fmt_spec)?;
                let target_dir = out_dir.unwrap_or_else(|| PathBuf::from("out"));
                let stem = image
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("waraqa-page");
                let doc = Document {
                    title: Some(stem.to_string()),
                    author: None,
                    source_path: Some(image.clone()),
                    total_elapsed_ms: page.elapsed_ms,
                    pages: vec![page],
                };
                let export_opts = ExportOptions {
                    pdfium_path: cli.pdfium,
                    ..ExportOptions::default()
                };
                let files = export_many(&doc, &fmt_list, &target_dir, stem, &export_opts)?;
                println!(
                    "Exported {} file(s) to {}:",
                    files.len(),
                    target_dir.display()
                );
                for f in files {
                    println!(
                        "  - {:<15} {:>10}  {}",
                        f.format.as_str(),
                        format_mb(f.size_bytes),
                        f.path.display()
                    );
                }
                return Ok(());
            }

            let rendered = if json {
                serde_json::to_string_pretty(&page)?
            } else if markdown {
                page.to_markdown()
            } else {
                page.plain_text()
            };

            if let Some(out_path) = output {
                std::fs::write(&out_path, rendered.as_bytes())?;
                println!(
                    "Wrote OCR output ({} lines, {} regions, {} blocks, {:.1}% conf, {} ms) to {}",
                    page.lines.len(),
                    page.regions.len(),
                    page.blocks.len(),
                    page.mean_confidence() * 100.0,
                    page.elapsed_ms,
                    out_path.display()
                );
            } else {
                println!("{rendered}");
                eprintln!(
                    "\n[waraqa] {} lines | {} regions | {} blocks | mean conf: {:.1}% | elapsed: {} ms",
                    page.lines.len(),
                    page.regions.len(),
                    page.blocks.len(),
                    page.mean_confidence() * 100.0,
                    page.elapsed_ms
                );
            }
        }
        Commands::OcrPdf {
            pdf,
            pages,
            dpi,
            split_spreads,
            variant,
            mode,
            workers,
            threads,
            no_auto_orient,
            checkpoint,
            page_breaks,
            markdown,
            json,
            output,
            formats,
            out_dir,
        } => {
            let v: ModelVariant = variant.parse()?;
            let pipeline_mode = parse_pipeline_mode(&mode)?;
            let page_range = PageRange::parse(&pages)?;
            let spread_mode = parse_spread_mode(&split_spreads)?;

            let mut job = PdfOcrJobConfig {
                render: PdfRenderConfig {
                    dpi,
                    split_spreads: spread_mode,
                    ..PdfRenderConfig::default()
                },
                page_range,
                checkpoint_path: checkpoint,
                pdfium_path: cli.pdfium.clone(),
                ort_runtime_path: cli.runtime,
                ..PdfOcrJobConfig::default()
            };
            job.ocr.variant = v;
            job.ocr.pipeline_mode = pipeline_mode;
            job.ocr.auto_orient = !no_auto_orient;
            if let Some(w) = workers {
                job.workers = w.max(1);
            }
            if let Some(t) = threads {
                job.ocr.threads = t.max(1);
            }

            let control = PipelineControl::new();
            let result = run_pdf_ocr(&pdf, &manager, &job, &control, |p| {
                if p.resumed_from_checkpoint {
                    eprintln!(
                        "[waraqa] resumed {}/{} pages from checkpoint",
                        p.completed_pages, p.total_pages
                    );
                } else {
                    let eta_str = p
                        .eta_seconds
                        .map(|s| format!("{s:.1}s"))
                        .unwrap_or_else(|| "-".into());
                    eprintln!(
                        "[waraqa] page {}/{} done (idx {}) | {:.1} pages/min | ETA: {}",
                        p.completed_pages,
                        p.total_pages,
                        p.last_completed_page + 1,
                        p.pages_per_minute,
                        eta_str
                    );
                }
            })?;

            if let Some(fmt_spec) = formats {
                let fmt_list = parse_formats(&fmt_spec)?;
                let target_dir = out_dir.unwrap_or_else(|| PathBuf::from("out"));
                let stem = pdf
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("waraqa-book");
                let export_opts = ExportOptions {
                    include_page_breaks: page_breaks,
                    pdfium_path: cli.pdfium,
                    ..ExportOptions::default()
                };
                let files =
                    export_many(&result.document, &fmt_list, &target_dir, stem, &export_opts)?;
                println!(
                    "Exported {} file(s) ({} pages, {} ms) to {}:",
                    files.len(),
                    result.document.pages.len(),
                    result.elapsed_ms,
                    target_dir.display()
                );
                for f in files {
                    println!(
                        "  - {:<15} {:>10}  {}",
                        f.format.as_str(),
                        format_mb(f.size_bytes),
                        f.path.display()
                    );
                }
                return Ok(());
            }

            let rendered = if json {
                serde_json::to_string_pretty(&result.document)?
            } else if markdown {
                result.to_markdown(page_breaks)
            } else {
                result.full_text(page_breaks)
            };

            if let Some(out_path) = output {
                std::fs::write(&out_path, rendered.as_bytes())?;
                println!(
                    "Wrote PDF OCR output ({} pages, {} resumed, {} ms) to {}",
                    result.document.pages.len(),
                    result.resumed_pages_count,
                    result.elapsed_ms,
                    out_path.display()
                );
            } else {
                println!("{rendered}");
                eprintln!(
                    "\n[waraqa] completed {} pages ({} resumed) in {} ms",
                    result.document.pages.len(),
                    result.resumed_pages_count,
                    result.elapsed_ms
                );
            }
        }
    }

    Ok(())
}
