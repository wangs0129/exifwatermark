use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};

/// Priority list of Chinese font family names to search for
const FONT_PRIORITY: &[&str] = &[
    "Noto Sans CJK",
    "Source Han Sans",
    "WenQuanYi Micro Hei",
    "WQY",
    "SimSun",
    "SimHei",
    "Microsoft YaHei",
    "AR PL UMing CN",
];

/// Find all candidate Chinese fonts on the system
pub fn find_chinese_fonts() -> AppResult<Vec<PathBuf>> {
    let mut candidates = Vec::new();
    let scan_dirs = get_scan_directories();

    for dir in &scan_dirs {
        if dir.is_dir() {
            find_fonts_in_directory(dir, &mut candidates)?;
        }
    }

    // Deduplicate by file name
    candidates.dedup_by(|a, b| {
        a.file_name() == b.file_name()
    });

    Ok(candidates)
}

/// Select the best font from candidates based on priority
pub fn select_best_font(candidates: &[PathBuf]) -> AppResult<PathBuf> {
    if candidates.is_empty() {
        return Err(AppError::FontError(
            "No Chinese fonts found on the system. Please install a CJK font like 'noto-fonts-cjk'."
                .to_string(),
        ));
    }

    // Try to match against priority list
    for family in FONT_PRIORITY {
        for candidate in candidates {
            if let Some(name) = candidate.file_name() {
                let name_str = name.to_string_lossy().to_lowercase();
                // Remove spaces/dashes from family name for flexible matching
                let family_clean: String = family.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
                if name_str.contains(&family_clean.to_lowercase()) || name_str.contains(family.to_lowercase().trim()) {
                    return Ok(candidate.clone());
                }
            }
        }
    }

    // Fallback: return first candidate
    Ok(candidates[0].clone())
}

/// Get directories to scan for fonts
fn get_scan_directories() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
    ];

    // Add user font directories
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(PathBuf::from(format!("{}/.local/share/fonts", home)));
        dirs.push(PathBuf::from(format!("{}/.fonts", home)));
    }

    dirs
}

/// Recursively find font files in a directory
fn find_fonts_in_directory(dir: &Path, candidates: &mut Vec<PathBuf>) -> AppResult<()> {
    let font_extensions = ["ttf", "otf", "woff", "woff2", "ttc"];

    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();

        if path.is_dir() {
            // Recurse into subdirectories (but limit depth to avoid infinite loops)
            find_fonts_in_directory(&path, candidates)?;
        } else if let Some(ext) = path.extension() {
            if let Some(ext_str) = ext.to_str() {
                if font_extensions.contains(&ext_str.to_lowercase().as_str()) {
                    candidates.push(path);
                }
            }
        }
    }

    Ok(())
}

/// Load font bytes from a path
pub fn load_font_bytes(path: &Path) -> AppResult<Vec<u8>> {
    std::fs::read(path)
        .map_err(|e| AppError::FontError(format!("Failed to read font file '{}': {}", path.display(), e)))
}

/// Auto-detect or use provided font path
pub fn resolve_font_path(provided: Option<&Path>) -> AppResult<PathBuf> {
    if let Some(path) = provided {
        if path.exists() {
            return Ok(path.to_path_buf());
        }
        return Err(AppError::FontError(format!(
            "Specified font file does not exist: {}",
            path.display()
        )));
    }

    // Auto-detect
    let candidates = find_chinese_fonts()?;
    select_best_font(&candidates)
}
