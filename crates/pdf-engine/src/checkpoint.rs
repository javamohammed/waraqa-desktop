//! Append-only JSONL checkpoint store for resumable multi-page PDF OCR jobs.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use waraqa_ocr_core::{RecognizedPage, StructuredPage, build_fast_structured_page};

use crate::error::{PdfError, Result};

/// Persists completed [`StructuredPage`] records line-by-line (JSONL) so long book OCR runs
/// can be paused, cancelled, or resumed after interruption without repeating completed pages.
#[derive(Debug)]
pub struct CheckpointStore {
    path: PathBuf,
    file: File,
}

impl CheckpointStore {
    /// Load any valid completed pages from `path` (if it exists) and open the file for appending.
    ///
    /// Any trailing truncated/corrupt line left by an abrupt power loss is skipped gracefully.
    pub fn open_and_load(
        path: impl Into<PathBuf>,
    ) -> Result<(Self, HashMap<usize, StructuredPage>)> {
        let path = path.into();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }

        let mut existing = HashMap::new();
        if path.is_file() {
            let reader_file = File::open(&path)?;
            let reader = BufReader::new(reader_file);
            for line in reader.lines() {
                let Ok(line) = line else {
                    break;
                };
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Ok(page) = serde_json::from_str::<StructuredPage>(trimmed) {
                    existing.insert(page.page_index, page);
                } else if let Ok(legacy) = serde_json::from_str::<RecognizedPage>(trimmed) {
                    let upgraded = build_fast_structured_page(legacy);
                    existing.insert(upgraded.page_index, upgraded);
                }
            }
        }

        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok((Self { path, file }, existing))
    }

    /// Path to the JSONL checkpoint file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Append one completed structured page and flush immediately to disk.
    pub fn append_page(&mut self, page: &StructuredPage) -> Result<()> {
        let line = serde_json::to_string(page).map_err(|e| PdfError::Checkpoint(e.to_string()))?;
        writeln!(self.file, "{line}")?;
        self.file.flush()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use waraqa_ocr_core::{BoundingBox, RecognizedLine};

    fn sample_page(idx: usize, text: &str) -> StructuredPage {
        build_fast_structured_page(RecognizedPage {
            page_index: idx,
            width: 800,
            height: 1200,
            rotation: 0,
            lines: vec![RecognizedLine {
                bounds: BoundingBox {
                    x1: 10.0,
                    y1: 20.0,
                    x2: 200.0,
                    y2: 50.0,
                },
                text: text.to_string(),
                visual: text.to_string(),
                confidence: 0.99,
            }],
            elapsed_ms: 120,
        })
    }

    #[test]
    fn checkpoint_roundtrips_and_tolerates_trailing_corrupt_line() {
        let dir = tempfile::tempdir().unwrap();
        let cp_path = dir.path().join("book.checkpoint.jsonl");

        {
            let (mut store, existing) = CheckpointStore::open_and_load(&cp_path).unwrap();
            assert!(existing.is_empty());
            store.append_page(&sample_page(0, "الصفحة الأولى")).unwrap();
            store
                .append_page(&sample_page(1, "الصفحة الثانية"))
                .unwrap();
        }

        // Simulate abrupt power loss writing a half-line.
        {
            let mut f = OpenOptions::new().append(true).open(&cp_path).unwrap();
            write!(f, "{{\"page_index\": 2, \"truncated").unwrap();
        }

        let (_store, loaded) = CheckpointStore::open_and_load(&cp_path).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[&0].plain_text(), "الصفحة الأولى");
        assert_eq!(loaded[&1].plain_text(), "الصفحة الثانية");
    }

    #[test]
    fn checkpoint_handles_500_page_large_book_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let cp_path = dir.path().join("large-500p.checkpoint.jsonl");

        {
            let (mut store, _) = CheckpointStore::open_and_load(&cp_path).unwrap();
            for idx in 0..500 {
                store
                    .append_page(&sample_page(idx, &format!("نص الصفحة رقم {}", idx + 1)))
                    .unwrap();
            }
        }

        let (_store, loaded) = CheckpointStore::open_and_load(&cp_path).unwrap();
        assert_eq!(loaded.len(), 500);
        assert_eq!(loaded[&0].plain_text(), "نص الصفحة رقم 1");
        assert_eq!(loaded[&499].plain_text(), "نص الصفحة رقم 500");
    }
}
