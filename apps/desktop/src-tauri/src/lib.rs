mod commands;

use std::path::PathBuf;

use commands::AppState;
use tauri::Manager;

fn discover_bundled_native_dir(app: &tauri::App) -> Option<PathBuf> {
    let res_dir = app.path().resource_dir().ok()?;
    let candidates = [
        res_dir.join("resources").join("native"),
        res_dir.join("native"),
        res_dir,
    ];
    let ort_name = waraqa_ocr_core::library_filename();
    let pdfium_name = waraqa_pdf_engine::pdfium_library_filename();
    candidates
        .into_iter()
        .find(|dir| dir.join(&ort_name).is_file() || dir.join(&pdfium_name).is_file())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let native_dir = discover_bundled_native_dir(app);
            app.manage(AppState::new(native_dir));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_system_status,
            commands::get_models_status,
            commands::download_model_artifacts,
            commands::import_models_from_dir,
            commands::inspect_input_file,
            commands::get_page_preview,
            commands::run_document_job,
            commands::update_page_text,
            commands::export_job_document,
            commands::remove_job_document,
            commands::control_ocr_job,
            commands::open_output_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Waraqa desktop application");
}
