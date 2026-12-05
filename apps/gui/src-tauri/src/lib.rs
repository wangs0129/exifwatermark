use std::path::PathBuf;

use exifwatermark::batch;
use exifwatermark::exif::ExifData;
use exifwatermark::font;
use exifwatermark::watermark::{OutputOptions, WatermarkOpts, WatermarkSettings};
use serde::Serialize;

#[derive(Debug, Serialize)]
struct AddResult {
    output: String,
}

#[tauri::command]
fn list_fonts() -> Result<Vec<String>, String> {
    font::list_font_families().map_err(|e| e.to_string())
}

#[tauri::command]
fn read_exif(path: String) -> Result<ExifData, String> {
    exifwatermark::exif::read_exif(PathBuf::from(path).as_path()).map_err(|e| e.to_string())
}

/// Runs on a worker thread so the UI can show "Saving…" instead of freezing.
#[tauri::command]
async fn add_watermark(
    input: String,
    settings: WatermarkSettings,
    output: Option<String>,
    overwrite: bool,
    write_exif: bool,
    format: Option<String>,
) -> Result<AddResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let input_path = PathBuf::from(&input);
        let opts = WatermarkOpts::from_settings(&settings).map_err(|e| e.to_string())?;
        let out_opts = OutputOptions {
            output: output.map(PathBuf::from),
            overwrite,
            format: format.filter(|s| !s.is_empty() && s != "auto"),
            write_exif,
        };

        let files = batch::find_images(&input_path, false).map_err(|e| e.to_string())?;
        if files.is_empty() {
            return Err("No supported image at that path".into());
        }
        if files.len() > 1 {
            return Err("Pick a single image file for now (batch UI later)".into());
        }

        let out =
            batch::process_single_add(&files[0], &opts, &out_opts).map_err(|e| e.to_string())?;
        Ok(AddResult {
            output: out.display().to_string(),
        })
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![list_fonts, read_exif, add_watermark])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
