use fontdb::{Family, Query, Weight};
use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};

/// Priority list of Chinese font family names to search for
const FONT_PRIORITY: &[&str] = &[
    "Noto Sans CJK SC",
    "Noto Sans CJK",
    "Noto Sans SC",
    "Noto Sans TC",
    "Noto Sans HK",
    "Source Han Sans",
    "Source Han Serif",
    "WenQuanYi Micro Hei",
    "WenQuanYi Zen Hei",
    "LXGW WenKai",
    "SimSun",
    "SimHei",
    "Microsoft YaHei",
    "Microsoft JhengHei",
    "AR PL UMing CN",
    "AR PL UKai CN",
];

/// Serif-ish fallbacks for brand / logo text
const BRAND_FONT_PRIORITY: &[&str] = &[
    "Noto Serif CJK SC",
    "Noto Serif CJK",
    "Noto Serif",
    "Source Han Serif",
    "FreeSerif",
    "DejaVu Serif",
    "Times New Roman",
    "Georgia",
];

/// Load font bytes from a path
pub fn load_font_bytes(path: &Path) -> AppResult<Vec<u8>> {
    std::fs::read(path).map_err(|e| {
        AppError::FontError(format!(
            "Failed to read font file '{}': {}",
            path.display(),
            e
        ))
    })
}

/// Resolve a font spec to a filesystem path.
///
/// `spec` may be:
/// - a file path (`/usr/share/fonts/.../Foo.ttf`)
/// - a font family name (`Noto Sans CJK SC`, `FreeSerif`)
/// - `None` → auto-detect a CJK-capable body font
pub fn resolve_font(spec: Option<&str>) -> AppResult<PathBuf> {
    resolve_font_with_priority(spec, FONT_PRIORITY)
}

/// Resolve brand/logo font (prefers serif); falls back to body auto-detect.
pub fn resolve_brand_font(spec: Option<&str>, body_fallback: &Path) -> AppResult<PathBuf> {
    if let Some(s) = spec {
        return resolve_font_with_priority(Some(s), BRAND_FONT_PRIORITY);
    }
    // Try serif auto-detect; otherwise reuse body font
    match resolve_font_with_priority(None, BRAND_FONT_PRIORITY) {
        Ok(p) => Ok(p),
        Err(_) => Ok(body_fallback.to_path_buf()),
    }
}

fn resolve_font_with_priority(spec: Option<&str>, priority: &[&str]) -> AppResult<PathBuf> {
    if let Some(raw) = spec.map(str::trim).filter(|s| !s.is_empty()) {
        let path = Path::new(raw);
        if path.exists() && path.is_file() {
            return Ok(path.to_path_buf());
        }
        // Treat as family name
        return lookup_family(raw).or_else(|_| {
            Err(AppError::FontError(format!(
                "Font not found as file or family name: '{}'. \
                 Pass a .ttf/.otf path or a family like \"Noto Sans CJK SC\".",
                raw
            )))
        });
    }

    let mut db = fontdb::Database::new();
    db.load_system_fonts();

    for family in priority {
        if let Some(path) = query_family(&db, family) {
            return Ok(path);
        }
    }

    // Last resort: any regular face
    if let Some(id) = db.query(&Query {
        weight: Weight::NORMAL,
        ..Default::default()
    }) {
        if let Some(face) = db.face(id) {
            if let fontdb::Source::File(ref p) = face.source {
                return Ok(p.clone());
            }
        }
    }

    Err(AppError::FontError(
        "No suitable font found. Install a font package or pass --font <path|family>.".to_string(),
    ))
}

fn lookup_family(name: &str) -> AppResult<PathBuf> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();

    if let Some(path) = query_family(&db, name) {
        return Ok(path);
    }

    // Case-insensitive / substring match against installed families
    let needle = name.to_lowercase();
    for face in db.faces() {
        for fam in &face.families {
            if fam.0.to_lowercase() == needle || fam.0.to_lowercase().contains(&needle) {
                if let fontdb::Source::File(ref p) = face.source {
                    return Ok(p.clone());
                }
            }
        }
    }

    Err(AppError::FontError(format!(
        "Font family not found: {}",
        name
    )))
}

fn query_family(db: &fontdb::Database, family: &str) -> Option<PathBuf> {
    let id = db.query(&Query {
        families: &[Family::Name(family)],
        weight: Weight::NORMAL,
        ..Default::default()
    })?;
    let face = db.face(id)?;
    match &face.source {
        fontdb::Source::File(p) => Some(p.clone()),
        _ => None,
    }
}

/// List installed font families (for --list-fonts)
pub fn list_font_families() -> AppResult<Vec<String>> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();

    let mut names = std::collections::BTreeSet::new();
    for face in db.faces() {
        for fam in &face.families {
            names.insert(fam.0.clone());
        }
    }
    Ok(names.into_iter().collect())
}
