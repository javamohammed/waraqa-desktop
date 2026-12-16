//! Structured JSON (`.json`) and streaming JSON Lines (`.jsonl`) exporters.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use waraqa_ocr_core::Document;

use crate::error::Result;
use crate::options::{ExportOptions, Exporter, OutputFormat, ensure_parent_dir};

pub struct JsonExporter;

impl Exporter for JsonExporter {
    fn format(&self) -> OutputFormat {
        OutputFormat::Json
    }

    fn export(&self, doc: &Document, output_path: &Path, _options: &ExportOptions) -> Result<()> {
        ensure_parent_dir(output_path)?;
        let json = serde_json::to_string_pretty(doc)?;
        std::fs::write(output_path, json.as_bytes())?;
        Ok(())
    }
}

pub struct JsonlExporter;

impl Exporter for JsonlExporter {
    fn format(&self) -> OutputFormat {
        OutputFormat::Jsonl
    }

    fn export(&self, doc: &Document, output_path: &Path, _options: &ExportOptions) -> Result<()> {
        ensure_parent_dir(output_path)?;
        let file = File::create(output_path)?;
        let mut writer = BufWriter::new(file);
        for page in &doc.pages {
            let line = serde_json::to_string(page)?;
            writeln!(writer, "{line}")?;
        }
        writer.flush()?;
        Ok(())
    }
}
