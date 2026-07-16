use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use crate::cli::AddArgs;
use crate::error::{AppError, AppResult};
use crate::watermark;

/// Find all image files in a path (file or directory)
pub fn find_images(path: &Path, recursive: bool) -> AppResult<Vec<PathBuf>> {
    let extensions = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "tiff", "nef", "cr2", "raw"];

    if path.is_file() {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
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
    } else {
        if let Ok(entries) = std::fs::read_dir(path) {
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
    }

    images.sort();
    Ok(images)
}

/// Process multiple files with add command
pub fn batch_add(files: &[PathBuf], args: &AddArgs) -> AppResult<ProcessingStats> {
    let mut stats = ProcessingStats::new();

    for file in files {
        stats.total += 1;
        println!("Processing: {}", file.display());

        match process_single_add(file, args) {
            Ok(output_path) => {
                stats.success += 1;
                println!("  → Saved to: {}", output_path.display());
            }
            Err(e) => {
                stats.failed += 1;
                eprintln!("  ✗ Error: {}", e);
            }
        }
    }

    println!("\nSummary: {} total, {} succeeded, {} failed",
        stats.total, stats.success, stats.failed);

    Ok(stats)
}

pub fn process_single_add(input: &Path, args: &AddArgs) -> AppResult<PathBuf> {
    let output = determine_output_path(input, args)?;
    watermark::add_watermark(input, &output, args)?;
    Ok(output)
}

fn determine_output_path(input: &Path, args: &AddArgs) -> AppResult<PathBuf> {
    // Explicit output path takes priority
    if let Some(ref output) = args.output {
        return Ok(output.clone());
    }

    // Overwrite mode
    if args.overwrite {
        return Ok(input.to_path_buf());
    }

    // Default: append _watermarked before extension
    let stem = input.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let ext = input.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("jpg");

    // If format override is specified, use that
    let final_ext = args.format.as_deref().unwrap_or(ext);

    let output_name = format!("{}_watermarked.{}", stem, final_ext);
    let output_dir = input.parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));

    Ok(output_dir.join(output_name))
}

#[derive(Debug, Default)]
pub struct ProcessingStats {
    pub total: usize,
    pub success: usize,
    pub failed: usize,
}

impl ProcessingStats {
    fn new() -> Self {
        ProcessingStats::default()
    }
}
