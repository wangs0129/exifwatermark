use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use crate::error::{AppError, AppResult};
use crate::watermark::{self, OutputOptions, WatermarkOpts};

/// Find all image files in a path (file or directory)
pub fn find_images(path: &Path, recursive: bool) -> AppResult<Vec<PathBuf>> {
    let extensions = [
        "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "nef", "cr2", "cr3",
        "raf", "orf", "sr2", "dng", "arw", "raw",
    ];

    if path.is_file() {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if extensions.contains(&ext.as_str()) {
            return Ok(vec![path.to_path_buf()]);
        }
        return Err(AppError::ValidationError(format!(
            "Unsupported file format: {}",
            ext
        )));
    }

    if !path.is_dir() {
        return Err(AppError::ValidationError(format!(
            "Path does not exist: {}",
            path.display()
        )));
    }

    let mut images = Vec::new();

    if recursive {
        for entry in WalkDir::new(path)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let file_path = entry.path();
            if file_path.is_file() {
                if let Some(ext) = file_path.extension() {
                    let ext_str = ext.to_string_lossy().to_lowercase();
                    if extensions.contains(&ext_str.as_str()) {
                        images.push(file_path.to_path_buf());
                    }
                }
            }
        }
    } else if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.filter_map(|e| e.ok()) {
            let file_path = entry.path();
            if file_path.is_file() {
                if let Some(ext) = file_path.extension() {
                    let ext_str = ext.to_string_lossy().to_lowercase();
                    if extensions.contains(&ext_str.as_str()) {
                        images.push(file_path.to_path_buf());
                    }
                }
            }
        }
    }

    images.sort();
    Ok(images)
}

/// Process multiple files; does not print (shells handle logging).
pub fn batch_add(
    files: &[PathBuf],
    opts: &WatermarkOpts,
    output: &OutputOptions,
) -> AppResult<ProcessingStats> {
    batch_add_with_progress(files, opts, output, |_, _, _, _| {})
}

/// Same as [`batch_add`], with a per-file callback `(index, total, input, result)`.
pub fn batch_add_with_progress<F>(
    files: &[PathBuf],
    opts: &WatermarkOpts,
    output: &OutputOptions,
    mut on_progress: F,
) -> AppResult<ProcessingStats>
where
    F: FnMut(usize, usize, &Path, Result<&Path, &str>),
{
    let mut stats = ProcessingStats::new();
    let total = files.len();

    if let Some(ref dir) = output.output_dir {
        std::fs::create_dir_all(dir).map_err(AppError::IoError)?;
    }

    for (i, file) in files.iter().enumerate() {
        stats.total += 1;
        match process_single_add(file, opts, output, total > 1) {
            Ok(output_path) => {
                on_progress(i + 1, total, file, Ok(output_path.as_path()));
                stats.success += 1;
                stats.outputs.push(output_path);
            }
            Err(e) => {
                let msg = e.to_string();
                on_progress(i + 1, total, file, Err(msg.as_str()));
                stats.failed += 1;
                stats.errors.push((file.clone(), msg));
            }
        }
    }

    Ok(stats)
}

pub fn process_single_add(
    input: &Path,
    opts: &WatermarkOpts,
    output: &OutputOptions,
    batch: bool,
) -> AppResult<PathBuf> {
    let out = determine_output_path(input, output, batch)?;
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent).map_err(AppError::IoError)?;
        }
    }
    watermark::add_watermark_with_opts(input, &out, opts, output.write_exif)?;
    Ok(out)
}

/// `batch` true: never write every file to the same `-o` file path.
pub fn determine_output_path(
    input: &Path,
    output: &OutputOptions,
    batch: bool,
) -> AppResult<PathBuf> {
    if output.overwrite {
        return Ok(input.to_path_buf());
    }

    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let ext = input.extension().and_then(|e| e.to_str()).unwrap_or("jpg");
    let final_ext = output.format.as_deref().unwrap_or(ext);
    let output_name = format!("{}_watermarked.{}", stem, final_ext);

    if let Some(ref dir) = output.output_dir {
        return Ok(dir.join(&output_name));
    }

    if let Some(ref path) = output.output {
        if path.is_dir() || batch {
            if path.is_dir() {
                return Ok(path.join(&output_name));
            }
            // batch + -o file: fall through to sidecar next to each input
        } else {
            return Ok(path.clone());
        }
    }

    let output_dir = input
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));

    Ok(output_dir.join(output_name))
}

#[derive(Debug, Default, serde::Serialize)]
pub struct ProcessingStats {
    pub total: usize,
    pub success: usize,
    pub failed: usize,
    pub outputs: Vec<PathBuf>,
    pub errors: Vec<(PathBuf, String)>,
}

impl ProcessingStats {
    fn new() -> Self {
        ProcessingStats::default()
    }
}
