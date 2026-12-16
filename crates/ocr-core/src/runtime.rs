//! Cross-platform ONNX Runtime shared library locator and process-wide shared Environment.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;

use crate::error::{OcrError, Result};

static SHARED_ENV: OnceLock<Mutex<Option<(PathBuf, Environment)>>> = OnceLock::new();

/// Platform-specific ONNX Runtime shared library filename.
pub fn library_filename() -> String {
    format!(
        "{}onnxruntime{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    )
}

/// Platform-specific subdirectory name used inside `libs/` during development.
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

/// Discover the ONNX Runtime shared library (`onnxruntime.dll` / `libonnxruntime.so`) using:
/// 1. Explicit caller override path
/// 2. `ORT_DYLIB_PATH` environment variable
/// 3. Beside the current executable (bundled desktop/CLI release)
/// 4. `resources/native/` beside the executable (Tauri bundled resources)
/// 5. Dev workspace `libs/<platform>/` walking up from current directory or executable
pub fn locate_runtime_library(explicit_path: Option<&Path>) -> Result<PathBuf> {
    let lib_name = library_filename();

    if let Some(p) = explicit_path {
        if p.is_file() {
            return Ok(p.to_path_buf());
        }
        return Err(OcrError::Runtime(format!(
            "specified ONNX Runtime library does not exist: {}",
            p.display()
        )));
    }

    if let Some(env_path) = std::env::var_os("ORT_DYLIB_PATH").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(env_path);
        if p.is_file() {
            return Ok(p);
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

    Err(OcrError::RuntimeNotFound {
        library_name: lib_name,
    })
}

/// Initialize or retrieve the process-wide shared ONNX Runtime [`Environment`].
///
/// Sharing one environment lets `waraqa` (Stage 1) and the full book layout / couplets
/// ONNX models (Stage 3) coexist cleanly inside the same desktop or CLI process.
pub fn shared_environment(explicit_path: Option<&Path>) -> Result<Environment> {
    let cell = SHARED_ENV.get_or_init(|| Mutex::new(None));
    let mut guard = cell
        .lock()
        .map_err(|_| OcrError::Runtime("ONNX Runtime environment lock poisoned".into()))?;

    if let Some((_, env)) = guard.as_ref() {
        return Ok(env.clone());
    }

    let resolved = locate_runtime_library(explicit_path)?;
    let builder = ort::init_from(&resolved).map_err(|e| OcrError::Runtime(e.to_string()))?;
    let env = builder
        .with_name("waraqa")
        .build()
        .map_err(|e| OcrError::Runtime(e.to_string()))?;

    *guard = Some((resolved, env.clone()));
    Ok(env)
}

/// Build an optimized CPU ONNX Runtime [`Session`] attached to the shared process-wide [`Environment`].
pub fn build_cpu_session(
    environment: &Environment,
    model_path: &Path,
    threads: usize,
) -> Result<Session> {
    let cpu_device = environment
        .devices()
        .find(|device| matches!(device.ep(), Ok("CPUExecutionProvider")))
        .ok_or_else(|| {
            OcrError::Runtime(
                "ONNX Runtime does not expose its built-in CPUExecutionProvider device".into(),
            )
        })?;

    let cpu_provider = ort::ep::CPU::default()
        .with_arena_allocator(false)
        .build()
        .error_on_failure();

    Session::builder(environment)
        .map_err(|e| OcrError::Runtime(e.to_string()))?
        .with_no_environment_execution_providers()
        .map_err(|e| OcrError::Runtime(e.to_string()))?
        .with_devices([cpu_device], None)
        .map_err(|e| OcrError::Runtime(e.to_string()))?
        .with_execution_providers([cpu_provider])
        .map_err(|e| OcrError::Runtime(e.to_string()))?
        .with_independent_thread_pool()
        .map_err(|e| OcrError::Runtime(e.to_string()))?
        .with_intra_threads(threads.max(1))
        .map_err(|e| OcrError::Runtime(e.to_string()))?
        .with_inter_threads(1)
        .map_err(|e| OcrError::Runtime(e.to_string()))?
        .with_parallel_execution(false)
        .map_err(|e| OcrError::Runtime(e.to_string()))?
        .with_intra_op_spinning(false)
        .map_err(|e| OcrError::Runtime(e.to_string()))?
        .with_inter_op_spinning(false)
        .map_err(|e| OcrError::Runtime(e.to_string()))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| OcrError::Runtime(e.to_string()))?
        .commit_from_file(model_path)
        .map_err(|e| OcrError::Runtime(e.to_string()))
}
