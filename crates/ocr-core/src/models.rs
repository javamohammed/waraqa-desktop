//! Model registry, SHA-256 verification, streaming downloads with progress callbacks,
//! and offline local import for all `ieasybooks-org/waraqa` ONNX artifacts.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{OcrError, Result};
use crate::types::{ModelVariant, PipelineMode};

/// Every ONNX model artifact published under `ieasybooks-org/waraqa`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModelArtifact {
    /// Default FP16 Arabic line reader (`models/v1.onnx`, ~24.3 MB).
    ReaderV1Fp16,
    /// Quantized INT8 Arabic line reader (`models/v1-int8.onnx`, ~14.4 MB).
    ReaderV1Int8,
    /// PP-OCRv5 DBNet text-line detector (`book/lines.onnx`, ~4.8 MB).
    LinesDetector,
    /// Fine-tuned Docling Heron document layout detector (`book/layout.onnx`, ~171.8 MB).
    LayoutDetector,
    /// Arabic poetry couplet pairing helper (`book/couplets.onnx`, ~7.7 MB).
    CoupletsDetector,
    /// Table structure model (`book/tables.onnx`, ~7.8 MB).
    TablesDetector,
    /// Optional English line reader for mixed-script pages (`book/english.onnx`, ~7.9 MB).
    EnglishReader,
}

/// Pinned metadata for one ONNX artifact from Hugging Face `ieasybooks-org/waraqa`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ArtifactSpec {
    pub artifact: ModelArtifact,
    /// Filename stored inside the local model directory.
    pub filename: &'static str,
    /// Human-readable Arabic label for UI display.
    pub label_ar: &'static str,
    /// Pinned Hugging Face download URL.
    pub url: &'static str,
    /// Exact expected size in bytes.
    pub bytes: u64,
    /// Expected lowercase hex SHA-256 digest.
    pub sha256: &'static str,
}

/// All pinned ONNX artifacts in `ieasybooks-org/waraqa`.
pub const ALL_ARTIFACTS: &[ArtifactSpec] = &[
    ArtifactSpec {
        artifact: ModelArtifact::ReaderV1Fp16,
        filename: "v1.onnx",
        label_ar: "نموذج القراءة العربية (FP16 — دقة عالية)",
        url: "https://huggingface.co/ieasybooks-org/waraqa/resolve/v1/models/v1.onnx",
        bytes: 24_262_301,
        sha256: "4b365feb518204c465543c94174d839234c07d3f00444d1ed9b7d963ee3b65d5",
    },
    ArtifactSpec {
        artifact: ModelArtifact::ReaderV1Int8,
        filename: "v1-int8.onnx",
        label_ar: "نموذج القراءة العربية (INT8 — سريع وخفيف)",
        url: "https://huggingface.co/ieasybooks-org/waraqa/resolve/v1/models/v1-int8.onnx",
        bytes: 14_430_201,
        sha256: "37acb6288f5d557b0dbf16cbd864baa7aedd6cd10e630fbf8f4f2b5ce5b9f8a6",
    },
    ArtifactSpec {
        artifact: ModelArtifact::LinesDetector,
        filename: "lines.onnx",
        label_ar: "كاشف الأسطر النصية (DBNet)",
        url: "https://huggingface.co/ieasybooks-org/waraqa/resolve/v1/book/lines.onnx",
        bytes: 4_826_590,
        sha256: "6e58ad7b36ebe196f8dfabc26bb5a47e2dde247d8aba0c084149a00ef67af85e",
    },
    ArtifactSpec {
        artifact: ModelArtifact::LayoutDetector,
        filename: "layout.onnx",
        label_ar: "محلل تخطيط الصفحة (المتن، الشرح، الحواشي، العناوين)",
        url: "https://huggingface.co/ieasybooks-org/waraqa/resolve/main/book/layout.onnx",
        bytes: 171_773_250,
        sha256: "5ce841cb310364d095f77e3093f5c105f87ee31292b3699cc8827713740b399e",
    },
    ArtifactSpec {
        artifact: ModelArtifact::CoupletsDetector,
        filename: "couplets.onnx",
        label_ar: "كاشف الأبيات الشعرية (الشطرين)",
        url: "https://huggingface.co/ieasybooks-org/waraqa/resolve/main/book/couplets.onnx",
        bytes: 7_651_657,
        sha256: "dde9a28ca81d40702cce02293f76321425727a976eb74cddb74b15693f649139",
    },
    ArtifactSpec {
        artifact: ModelArtifact::TablesDetector,
        filename: "tables.onnx",
        label_ar: "محلل بنية الجداول",
        url: "https://huggingface.co/ieasybooks-org/waraqa/resolve/main/book/tables.onnx",
        bytes: 7_758_305,
        sha256: "d57a942af6a2f57d6a4a0372573c696a2379bf5857c45e2ac69993f3b334514b",
    },
    ArtifactSpec {
        artifact: ModelArtifact::EnglishReader,
        filename: "english.onnx",
        label_ar: "قارئ النصوص الإنجليزية المختلطة",
        url: "https://huggingface.co/ieasybooks-org/waraqa/resolve/main/book/english.onnx",
        bytes: 7_851_242,
        sha256: "4fe33db7096d5f684c4432f857f395c82a6cdfae783bee493aff207ee1e888fb",
    },
];

impl ModelArtifact {
    pub fn spec(self) -> &'static ArtifactSpec {
        ALL_ARTIFACTS
            .iter()
            .find(|s| s.artifact == self)
            .expect("every ModelArtifact variant has a spec")
    }

    pub fn from_filename(filename: &str) -> Option<Self> {
        ALL_ARTIFACTS
            .iter()
            .find(|s| s.filename.eq_ignore_ascii_case(filename))
            .map(|s| s.artifact)
    }

    /// Artifacts required to run the given recognition variant & pipeline mode.
    pub fn required_for(variant: ModelVariant, mode: PipelineMode) -> Vec<Self> {
        let reader = match variant {
            ModelVariant::V1Fp16 => Self::ReaderV1Fp16,
            ModelVariant::V1Int8 => Self::ReaderV1Int8,
        };
        match mode {
            PipelineMode::FastLines => vec![reader, Self::LinesDetector],
            PipelineMode::FullBook => vec![
                reader,
                Self::LinesDetector,
                Self::LayoutDetector,
                Self::CoupletsDetector,
            ],
        }
    }
}

/// On-disk installation status of a single model artifact.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactStatus {
    pub artifact: ModelArtifact,
    pub filename: String,
    pub label_ar: String,
    pub expected_bytes: u64,
    pub installed: bool,
    pub verified_size: bool,
    pub path: PathBuf,
}

/// Progress update emitted while downloading an ONNX model artifact.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub artifact: ModelArtifact,
    pub filename: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

impl DownloadProgress {
    pub fn percent(&self) -> f64 {
        if self.total_bytes == 0 {
            return 0.0;
        }
        (self.downloaded_bytes as f64 / self.total_bytes as f64) * 100.0
    }
}

/// Manages local caching, SHA-256 verification, downloading, and offline importing
/// of all Waraqa ONNX model artifacts.
#[derive(Debug, Clone)]
pub struct ModelManager {
    models_dir: PathBuf,
}

impl ModelManager {
    /// Create a model manager using the OS-standard local data directory:
    /// - Windows: `%LOCALAPPDATA%\waraqa\models`
    /// - Linux: `$XDG_DATA_HOME/waraqa/models` (or `~/.local/share/waraqa/models`)
    pub fn with_default_dir() -> Self {
        let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
        Self {
            models_dir: base.join("waraqa").join("models"),
        }
    }

    /// Create a model manager rooted at a custom directory.
    pub fn new(models_dir: impl Into<PathBuf>) -> Self {
        Self {
            models_dir: models_dir.into(),
        }
    }

    /// Directory where all verified `.onnx` artifacts are stored flat.
    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    /// Expected file path for a specific artifact.
    pub fn artifact_path(&self, artifact: ModelArtifact) -> PathBuf {
        self.models_dir.join(artifact.spec().filename)
    }

    /// Inspect installation status for all known Waraqa artifacts (fast metadata check).
    pub fn list_status(&self) -> Vec<ArtifactStatus> {
        ALL_ARTIFACTS
            .iter()
            .map(|spec| {
                let path = self.models_dir.join(spec.filename);
                let meta = fs::metadata(&path).ok();
                let installed = meta.as_ref().is_some_and(|m| m.is_file());
                let verified_size = meta
                    .as_ref()
                    .is_some_and(|m| m.is_file() && m.len() == spec.bytes);
                ArtifactStatus {
                    artifact: spec.artifact,
                    filename: spec.filename.to_string(),
                    label_ar: spec.label_ar.to_string(),
                    expected_bytes: spec.bytes,
                    installed,
                    verified_size,
                    path,
                }
            })
            .collect()
    }

    /// Strictly verify both file size and SHA-256 digest of a single artifact on disk.
    pub fn verify_artifact(&self, artifact: ModelArtifact) -> Result<PathBuf> {
        let spec = artifact.spec();
        let path = self.artifact_path(artifact);
        verify_file_against_spec(&path, spec)?;
        Ok(path)
    }

    /// Verify all artifacts required for the chosen variant and pipeline mode.
    pub fn verify_required(&self, variant: ModelVariant, mode: PipelineMode) -> Result<()> {
        for artifact in ModelArtifact::required_for(variant, mode) {
            self.verify_artifact(artifact)?;
        }
        Ok(())
    }

    /// Ensure an artifact is present and SHA-256 verified, downloading it if missing.
    pub fn ensure_artifact<F>(&self, artifact: ModelArtifact, mut on_progress: F) -> Result<PathBuf>
    where
        F: FnMut(DownloadProgress),
    {
        let spec = artifact.spec();
        let dest = self.artifact_path(artifact);
        if dest.is_file() && verify_file_against_spec(&dest, spec).is_ok() {
            on_progress(DownloadProgress {
                artifact,
                filename: spec.filename.to_string(),
                downloaded_bytes: spec.bytes,
                total_bytes: spec.bytes,
            });
            return Ok(dest);
        }

        fs::create_dir_all(&self.models_dir)?;

        let client = reqwest::blocking::Client::builder()
            .user_agent(concat!("waraqa-desktop/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| OcrError::Download {
                name: spec.filename.to_string(),
                reason: e.to_string(),
            })?;

        let mut response = client
            .get(spec.url)
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| OcrError::Download {
                name: spec.filename.to_string(),
                reason: e.to_string(),
            })?;

        let total_bytes = response.content_length().unwrap_or(spec.bytes);
        let mut tmp = tempfile::Builder::new()
            .prefix(".download-")
            .suffix(".tmp")
            .tempfile_in(&self.models_dir)?;

        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;
        let mut buf = [0u8; 64 * 1024];

        loop {
            let n = response.read(&mut buf)?;
            if n == 0 {
                break;
            }
            downloaded += n as u64;
            if downloaded > spec.bytes {
                return Err(OcrError::ModelVerification {
                    name: spec.filename.to_string(),
                    reason: format!(
                        "download exceeded expected size ({downloaded} > {} bytes)",
                        spec.bytes
                    ),
                });
            }
            tmp.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            on_progress(DownloadProgress {
                artifact,
                filename: spec.filename.to_string(),
                downloaded_bytes: downloaded,
                total_bytes,
            });
        }

        tmp.flush()?;

        if downloaded != spec.bytes {
            return Err(OcrError::ModelVerification {
                name: spec.filename.to_string(),
                reason: format!("expected {} bytes, got {downloaded} bytes", spec.bytes),
            });
        }

        let actual_sha = hex_lower(&hasher.finalize());
        if actual_sha != spec.sha256 {
            return Err(OcrError::ModelVerification {
                name: spec.filename.to_string(),
                reason: format!(
                    "SHA-256 mismatch (expected {}, got {actual_sha})",
                    spec.sha256
                ),
            });
        }

        // Atomic replace into final destination.
        tmp.persist(&dest).map_err(|e| OcrError::Io(e.error))?;
        Ok(dest)
    }

    /// Download and verify a list of artifacts sequentially with progress reporting.
    pub fn ensure_artifacts<F>(
        &self,
        artifacts: &[ModelArtifact],
        mut on_progress: F,
    ) -> Result<Vec<PathBuf>>
    where
        F: FnMut(DownloadProgress),
    {
        let mut paths = Vec::with_capacity(artifacts.len());
        for &artifact in artifacts {
            paths.push(self.ensure_artifact(artifact, &mut on_progress)?);
        }
        Ok(paths)
    }

    /// Offline import: verify a local `.onnx` file against its pinned SHA-256 and copy it
    /// atomically into the managed model cache.
    pub fn import_local_file(&self, artifact: ModelArtifact, source: &Path) -> Result<PathBuf> {
        let spec = artifact.spec();
        verify_file_against_spec(source, spec)?;
        fs::create_dir_all(&self.models_dir)?;

        let dest = self.artifact_path(artifact);
        if dest.canonicalize().ok() == source.canonicalize().ok() {
            return Ok(dest);
        }

        let mut tmp = tempfile::Builder::new()
            .prefix(".import-")
            .suffix(".tmp")
            .tempfile_in(&self.models_dir)?;
        let mut src_file = File::open(source)?;
        std::io::copy(&mut src_file, &mut tmp)?;
        tmp.flush()?;
        tmp.persist(&dest).map_err(|e| OcrError::Io(e.error))?;
        Ok(dest)
    }

    /// Offline import: scan a local directory (and `models/` or `book/` subdirectories) for any
    /// recognized Waraqa `.onnx` files, verify their SHA-256 digests, and import them.
    pub fn import_local_dir(&self, source_dir: &Path) -> Result<Vec<ModelArtifact>> {
        let mut imported = Vec::new();
        let search_dirs = [
            source_dir.to_path_buf(),
            source_dir.join("models"),
            source_dir.join("book"),
        ];

        for dir in search_dirs {
            if !dir.is_dir() {
                continue;
            }
            for entry in fs::read_dir(&dir)? {
                let entry = entry?;
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if let Some(artifact) = ModelArtifact::from_filename(name) {
                    self.import_local_file(artifact, &path)?;
                    if !imported.contains(&artifact) {
                        imported.push(artifact);
                    }
                }
            }
        }
        Ok(imported)
    }
}

fn verify_file_against_spec(path: &Path, spec: &ArtifactSpec) -> Result<()> {
    let meta = fs::metadata(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            OcrError::ModelMissing {
                name: spec.filename.to_string(),
                path: path.to_path_buf(),
            }
        } else {
            OcrError::Io(e)
        }
    })?;

    if !meta.is_file() {
        return Err(OcrError::ModelVerification {
            name: spec.filename.to_string(),
            reason: format!("{} is not a regular file", path.display()),
        });
    }

    if meta.len() != spec.bytes {
        return Err(OcrError::ModelVerification {
            name: spec.filename.to_string(),
            reason: format!("expected {} bytes, found {} bytes", spec.bytes, meta.len()),
        });
    }

    let actual_sha = sha256_file(path)?;
    if actual_sha != spec.sha256 {
        return Err(OcrError::ModelVerification {
            name: spec.filename.to_string(),
            reason: format!(
                "SHA-256 mismatch (expected {}, got {actual_sha})",
                spec.sha256
            ),
        });
    }

    Ok(())
}

pub(crate) fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_lower(&hasher.finalize()))
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_artifact_specs_have_valid_sha256_hex() {
        for spec in ALL_ARTIFACTS {
            assert_eq!(
                spec.sha256.len(),
                64,
                "invalid sha256 length for {}",
                spec.filename
            );
            assert!(
                spec.sha256
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
                "non-lowercase-hex sha256 for {}",
                spec.filename
            );
            assert!(spec.bytes > 0);
        }
    }

    #[test]
    fn required_artifacts_match_pipeline_mode() {
        let fast = ModelArtifact::required_for(ModelVariant::V1Int8, PipelineMode::FastLines);
        assert_eq!(
            fast,
            vec![ModelArtifact::ReaderV1Int8, ModelArtifact::LinesDetector]
        );

        let full = ModelArtifact::required_for(ModelVariant::V1Fp16, PipelineMode::FullBook);
        assert_eq!(
            full,
            vec![
                ModelArtifact::ReaderV1Fp16,
                ModelArtifact::LinesDetector,
                ModelArtifact::LayoutDetector,
                ModelArtifact::CoupletsDetector
            ]
        );
    }

    #[test]
    fn verify_missing_and_corrupt_files_fail_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let manager = ModelManager::new(dir.path());

        let err = manager
            .verify_artifact(ModelArtifact::LinesDetector)
            .unwrap_err();
        assert!(matches!(err, OcrError::ModelMissing { .. }));

        fs::write(
            manager.artifact_path(ModelArtifact::LinesDetector),
            b"corrupt",
        )
        .unwrap();
        let err = manager
            .verify_artifact(ModelArtifact::LinesDetector)
            .unwrap_err();
        assert!(matches!(err, OcrError::ModelVerification { .. }));
    }

    #[test]
    fn sha256_file_computes_exact_digest() {
        let dir = tempfile::tempdir().unwrap();
        let file_path = dir.path().join("hello.bin");
        fs::write(&file_path, b"hello").unwrap();
        let digest = sha256_file(&file_path).unwrap();
        assert_eq!(
            digest,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }
}
