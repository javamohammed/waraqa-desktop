//! Cross-platform PDFium shared library locator (`pdfium.dll` / `libpdfium.so`)
//! and process-wide singleton initialization.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use pdfium_render::prelude::Pdfium;

use crate::error::{PdfError, Result};

static PDFIUM_INSTANCE: OnceLock<Mutex<Option<Pdfium>>> = OnceLock::new();

/// Platform-specific PDFium shared library filename.
pub fn pdfium_library_filename() -> String {
    format!(
        "{}pdfium{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    )
}

fn platform_libs_subdir() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "windows-x64"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "linux-x64"
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64")
    )))]
    {
        "native"
    }
}

/// Discover `pdfium.dll` / `libpdfium.so` using:
/// 1. Explicit caller override path (either direct file or directory containing it)
/// 2. `PDFIUM_LIB_PATH` environment variable
/// 3. Beside the current executable
/// 4. `resources/native/` beside the executable (Tauri bundled resources)
/// 5. Dev workspace `libs/<platform>/` walking up from cwd or executable
pub fn locate_pdfium_library(explicit_path: Option<&Path>) -> Result<PathBuf> {
    let lib_name = pdfium_library_filename();

    if let Some(p) = explicit_path {
        if p.is_file() {
            return Ok(p.to_path_buf());
        }
        let in_dir = p.join(&lib_name);
        if in_dir.is_file() {
            return Ok(in_dir);
        }
        return Err(PdfError::Pdfium(format!(
            "specified PDFium library does not exist: {}",
            p.display()
        )));
    }

    if let Some(env_path) = std::env::var_os("PDFIUM_LIB_PATH").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(env_path);
        if p.is_file() {
            return Ok(p);
        }
        let in_dir = p.join(&lib_name);
        if in_dir.is_file() {
            return Ok(in_dir);
        }
    }

    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        let candidates = [
            exe_dir.join(&lib_name),
            exe_dir.join("resources").join("native").join(&lib_name),
        ];
        for candidate in candidates {
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }

    let subdir = platform_libs_subdir();
    let search_roots = [
        std::env::current_dir().ok(),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf)),
    ];

    for root in search_roots.into_iter().flatten() {
        let mut cursor: Option<&Path> = Some(root.as_path());
        while let Some(dir) = cursor {
            let candidate = dir.join("libs").join(subdir).join(&lib_name);
            if candidate.is_file() {
                return Ok(candidate);
            }
            cursor = dir.parent();
        }
    }

    Err(PdfError::PdfiumNotFound {
        library_name: lib_name,
    })
}

/// Execute `f` with the process-wide initialized [`Pdfium`] singleton.
///
/// PDFium bindings can only be initialized once per process; this helper ensures safe
/// reuse across metadata inspection, thumbnail rendering, and sequential/batch PDF jobs.
pub fn with_pdfium<T, F>(explicit_path: Option<&Path>, f: F) -> Result<T>
where
    F: FnOnce(&Pdfium) -> Result<T>,
{
    let cell = PDFIUM_INSTANCE.get_or_init(|| Mutex::new(None));
    let mut guard = cell
        .lock()
        .map_err(|_| PdfError::Pdfium("PDFium singleton lock poisoned".into()))?;

    if guard.is_none() {
        let lib_path = locate_pdfium_library(explicit_path)?;
        let bindings = Pdfium::bind_to_library(&lib_path)
            .map_err(|e| PdfError::Pdfium(format!("failed to load {}: {e}", lib_path.display())))?;
        *guard = Some(Pdfium::new(bindings));
    }

    let pdfium = guard.as_ref().expect("PDFium initialized above");
    f(pdfium)
}
