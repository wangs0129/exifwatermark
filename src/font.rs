use fontdb::Family;
use std::path::PathBuf;

use crate::error::{AppError, AppResult};

/// Priority list of Chinese font family names to search for
const FONT_PRIORITY: &[&str] = &[
    "Noto Sans CJK",
    "Noto Sans SC",
    "Noto Sans TC",
    "Noto Sans HK",
    "Source Han Sans",
    "Source Han Serif",
    "WenQuanYi Micro Hei",
    "WenQuanYi Zen Hei",
    "SimSun",
    "SimHei",
    "Microsoft YaHei",
    "Microsoft JhengHei",
    "AR PL UMing CN",
    "AR PL UKai CN",
];

#[allow(dead_code)]
/// Find all candidate fonts on the system using fontdb
pub fn find_chinese_fonts() -> AppResult<Vec<PathBuf>> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();

    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for face in db.faces() {
        if let fontdb::Source::File(path) = &face.source {
            if seen.insert(path.clone()) {
                candidates.push(path.clone());
            }
        }
    }

    Ok(candidates)
}

#[allow(dead_code)]
/// Select the best font from candidates based on priority
pub fn select_best_font(candidates: &[PathBuf]) -> AppResult<PathBuf> {
    if candidates.is_empty() {
        return Err(AppError::FontError(
            "No fonts found on the system. Please install a font package."
                .to_string(),
        ));
    }

    // Try to match against priority list
    for family in FONT_PRIORITY {
        for candidate in candidates {
            if let Some(name) = candidate.file_name() {
                let name_str = name.to_string_lossy().to_lowercase();
                let family_clean: String = family.chars()
                    .filter(|c| !c.is_whitespace() && *c != '-')
                    .collect();
                if name_str.contains(&family_clean.to_lowercase())
                    || name_str.contains(family.to_lowercase().trim())
                {
                    return Ok(candidate.clone());
                }
            }
        }
    }

    // Fallback: return first candidate
    Ok(candidates[0].clone())
}

/// Load font bytes from a path
pub fn load_font_bytes(path: &std::path::Path) -> AppResult<Vec<u8>> {
    std::fs::read(path)
        .map_err(|e| AppError::FontError(format!(
            "Failed to read font file '{}': {}",
            path.display(), e
        )))
}

/// Auto-detect or use provided font path
pub fn resolve_font_path(provided: Option<&std::path::Path>) -> AppResult<PathBuf> {
    if let Some(path) = provided {
        if path.exists() {
            return Ok(path.to_path_buf());
        }
        return Err(AppError::FontError(format!(
            "Specified font file does not exist: {}",
            path.display()
        )));
    }

    // Auto-detect using fontdb
    let mut db = fontdb::Database::new();
    db.load_system_fonts();

    // Try priority list
    for family in FONT_PRIORITY {
        if let Some(id) = db.query(&fontdb::Query {
            families: &[Family::Name(family)],
            ..Default::default()
        }) {
            if let Some(face) = db.face(id) {
                if let fontdb::Source::File(ref p) = face.source {
                    return Ok(p.clone());
                }
            }
        }
    }

    // Last resort: find any font
    if let Some(id) = db.query(&fontdb::Query {
        weight: fontdb::Weight::NORMAL,
        ..Default::default()
    }) {
        if let Some(face) = db.face(id) {
            if let fontdb::Source::File(ref p) = face.source {
                return Ok(p.clone());
            }
        }
    }

    Err(AppError::FontError(
        "No suitable font found on the system. Please install a font package or specify --font <path>."
            .to_string(),
    ))
}
