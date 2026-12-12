use std::path::PathBuf;
use std::sync::Mutex;

use exifwatermark::batch;
use exifwatermark::exif::ExifData;
use exifwatermark::font;
use exifwatermark::watermark::{
    encode_jpeg, load_preview_source, render_preview_jpeg, OutputOptions, PreviewSource,
    WatermarkOpts, WatermarkSettings, PREVIEW_MAX_EDGE,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

struct PreviewCache {
    source: PreviewSource,
    exif: ExifData,
}

struct AppState {
    preview: Mutex<Option<PreviewCache>>,
}

#[derive(Debug, Serialize)]
struct AddResult {
    output: String,
}

#[derive(Debug, Serialize)]
struct PreviewResult {
    jpeg_base64: String,
    width: u32,
    height: u32,
    orig_width: u32,
    orig_height: u32,
}

#[derive(Clone, Serialize)]
struct BatchProgress {
    current: usize,
    total: usize,
    input: String,
    output: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct BatchResult {
    total: usize,
    success: usize,
    failed: usize,
    outputs: Vec<String>,
    errors: Vec<(String, String)>,
}

fn jpeg_to_preview(jpeg: Vec<u8>, source: &PreviewSource) -> PreviewResult {
    PreviewResult {
        jpeg_base64: encode_b64(&jpeg),
        width: source.preview_width,
        height: source.preview_height,
        orig_width: source.orig_width,
        orig_height: source.orig_height,
    }
}

fn encode_b64(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as u32;
        let b = chunk.get(1).copied().unwrap_or(0) as u32;
        let c = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (a << 16) | (b << 8) | c;
        out.push(TABLE[((triple >> 18) & 63) as usize] as char);
        out.push(TABLE[((triple >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[tauri::command]
fn list_fonts() -> Result<Vec<String>, String> {
    font::list_font_families().map_err(|e| e.to_string())
}

#[tauri::command]
fn read_exif(path: String) -> Result<ExifData, String> {
    exifwatermark::exif::read_exif(PathBuf::from(path).as_path()).map_err(|e| e.to_string())
}

/// Decode + downscale once. Returns the unwatermarked preview JPEG immediately.
#[tauri::command]
async fn prepare_preview(path: String, app: AppHandle) -> Result<PreviewResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (source, exif) =
            load_preview_source(PathBuf::from(&path).as_path(), PREVIEW_MAX_EDGE)
                .map_err(|e| e.to_string())?;
        let jpeg = encode_jpeg(&source.image, 70).map_err(|e| e.to_string())?;
        let result = jpeg_to_preview(jpeg, &source);
        let state = app.state::<AppState>();
        *state.preview.lock().map_err(|e| e.to_string())? = Some(PreviewCache { source, exif });
        Ok(result)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

/// Frost + text on the cached downscaled image. No decode, no disk, no EXIF write.
#[tauri::command]
async fn preview_watermark(
    settings: WatermarkSettings,
    app: AppHandle,
) -> Result<PreviewResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (source, exif) = {
            let guard = state.preview.lock().map_err(|e| e.to_string())?;
            let cache = guard.as_ref().ok_or("Pick an image first")?;
            (cache.source.clone(), cache.exif.clone())
        };
        let opts = WatermarkOpts::from_settings(&settings).map_err(|e| e.to_string())?;
        let jpeg = render_preview_jpeg(&source, &opts, &exif, 72).map_err(|e| e.to_string())?;
        Ok(jpeg_to_preview(jpeg, &source))
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
fn list_batch_images(path: String, recursive: bool) -> Result<Vec<String>, String> {
    let files = batch::find_images(PathBuf::from(path).as_path(), recursive)
        .map_err(|e| e.to_string())?;
    Ok(files
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect())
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
            output_dir: None,
            overwrite,
            format: format.filter(|s| !s.is_empty() && s != "auto"),
            write_exif,
        };

        let files = batch::find_images(&input_path, false).map_err(|e| e.to_string())?;
        if files.is_empty() {
            return Err("No supported image at that path".into());
        }
        if files.len() > 1 {
            return Err("Use batch mode for a folder".into());
        }

        let out = batch::process_single_add(&files[0], &opts, &out_opts, false)
            .map_err(|e| e.to_string())?;
        Ok(AddResult {
            output: out.display().to_string(),
        })
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

fn run_batch(
    app: AppHandle,
    files: Vec<PathBuf>,
    settings: WatermarkSettings,
    output_dir: Option<String>,
    overwrite: bool,
    write_exif: bool,
    format: Option<String>,
) -> Result<BatchResult, String> {
    let opts = WatermarkOpts::from_settings(&settings).map_err(|e| e.to_string())?;
    let out_opts = OutputOptions {
        output: None,
        output_dir: output_dir.filter(|s| !s.is_empty()).map(PathBuf::from),
        overwrite,
        format: format.filter(|s| !s.is_empty() && s != "auto"),
        write_exif,
    };

    let stats = batch::batch_add_with_progress(&files, &opts, &out_opts, |cur, total, inp, res| {
        let payload = match res {
            Ok(out) => BatchProgress {
                current: cur,
                total,
                input: inp.display().to_string(),
                output: Some(out.display().to_string()),
                error: None,
            },
            Err(e) => BatchProgress {
                current: cur,
                total,
                input: inp.display().to_string(),
                output: None,
                error: Some(e.to_string()),
            },
        };
        let _ = app.emit("batch-progress", payload);
    })
    .map_err(|e| e.to_string())?;

    Ok(BatchResult {
        total: stats.total,
        success: stats.success,
        failed: stats.failed,
        outputs: stats
            .outputs
            .iter()
            .map(|p| p.display().to_string())
            .collect(),
        errors: stats
            .errors
            .iter()
            .map(|(p, e)| (p.display().to_string(), e.clone()))
            .collect(),
    })
}

#[tauri::command]
async fn add_watermark_batch(
    app: AppHandle,
    input: String,
    recursive: bool,
    settings: WatermarkSettings,
    output_dir: Option<String>,
    overwrite: bool,
    write_exif: bool,
    format: Option<String>,
) -> Result<BatchResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let files = batch::find_images(PathBuf::from(&input).as_path(), recursive)
            .map_err(|e| e.to_string())?;
        if files.is_empty() {
            return Err("No supported images at that path".into());
        }
        run_batch(
            app, files, settings, output_dir, overwrite, write_exif, format,
        )
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
async fn add_watermark_paths(
    app: AppHandle,
    paths: Vec<String>,
    settings: WatermarkSettings,
    output_dir: Option<String>,
    overwrite: bool,
    write_exif: bool,
    format: Option<String>,
) -> Result<BatchResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let files: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        if files.is_empty() {
            return Err("No files selected".into());
        }
        run_batch(
            app, files, settings, output_dir, overwrite, write_exif, format,
        )
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            preview: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            list_fonts,
            read_exif,
            prepare_preview,
            preview_watermark,
            list_batch_images,
            add_watermark,
            add_watermark_batch,
            add_watermark_paths
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
