use std::path::{Path, PathBuf};

use ab_glyph::{point, Font, PxScale, ScaleFont};
use image::{DynamicImage, Rgba};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::exif::ExifData;
use crate::font;

/// Clap-/UI-free watermark settings (shared by CLI and GUI).
#[derive(Debug, Clone)]
pub struct WatermarkOpts {
    pub border_bottom: u32,
    /// Horizontal inset for the three zones (0 = auto from panel height)
    pub border_side: u32,
    pub font_path: PathBuf,
    pub font_brand_path: PathBuf,
    pub font_size: u32,
    pub font_size_brand: Option<u32>,
    /// Explicit logo path from --logo (auto-resolve happens later with EXIF make)
    pub logo: Option<PathBuf>,
    pub logo_tint: bool,
    pub text_color: Rgba<u8>,
    pub opacity: f32,
    pub blur_radius: u32,
}

/// Serializable settings used to build [`WatermarkOpts`] (fonts resolved here).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WatermarkSettings {
    pub border_height: u32,
    pub border_side: Option<u32>,
    pub font: Option<String>,
    pub font_brand: Option<String>,
    pub font_size: u32,
    pub font_size_brand: Option<u32>,
    pub logo: Option<PathBuf>,
    pub logo_tint: bool,
    /// Legacy solid fill; validated but unused by embedded frost
    pub color: String,
    pub text_color: String,
    pub opacity: f32,
    pub blur_radius: u32,
}

impl Default for WatermarkSettings {
    fn default() -> Self {
        Self {
            border_height: 0,
            border_side: None,
            font: None,
            font_brand: None,
            font_size: 12,
            font_size_brand: None,
            logo: None,
            logo_tint: false,
            color: "#000000".into(),
            text_color: "#ffffff".into(),
            opacity: 0.7,
            blur_radius: 3,
        }
    }
}

impl WatermarkOpts {
    /// Parse hex color string to Rgba
    pub fn parse_hex_color(hex: &str) -> AppResult<Rgba<u8>> {
        let hex = hex.trim_start_matches('#');
        if hex.len() != 6 && hex.len() != 8 {
            return Err(AppError::FormatError(format!(
                "Invalid hex color: {}",
                hex
            )));
        }

        let r = u8::from_str_radix(&hex[0..2], 16).map_err(|_| {
            AppError::FormatError(format!("Invalid hex color: {}", hex))
        })?;
        let g = u8::from_str_radix(&hex[2..4], 16).map_err(|_| {
            AppError::FormatError(format!("Invalid hex color: {}", hex))
        })?;
        let b = u8::from_str_radix(&hex[4..6], 16).map_err(|_| {
            AppError::FormatError(format!("Invalid hex color: {}", hex))
        })?;

        let a = if hex.len() == 8 {
            u8::from_str_radix(&hex[6..8], 16).map_err(|_| {
                AppError::FormatError(format!("Invalid hex color: {}", hex))
            })?
        } else {
            255
        };

        Ok(Rgba([r, g, b, a]))
    }

    /// Resolve fonts and colours from UI/CLI settings.
    pub fn from_settings(s: &WatermarkSettings) -> AppResult<Self> {
        let font_path = font::resolve_font(s.font.as_deref())?;
        let font_brand_path =
            font::resolve_brand_font(s.font_brand.as_deref(), &font_path)?;
        let _ = Self::parse_hex_color(&s.color)?;
        let text_color = Self::parse_hex_color(&s.text_color)?;

        Ok(WatermarkOpts {
            border_bottom: s.border_height,
            border_side: s.border_side.unwrap_or(0),
            font_path,
            font_brand_path,
            font_size: s.font_size,
            font_size_brand: s.font_size_brand,
            logo: s.logo.clone(),
            logo_tint: s.logo_tint,
            text_color,
            opacity: s.opacity,
            blur_radius: s.blur_radius,
        })
    }
}

/// Output path / EXIF write options for a single add job.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputOptions {
    /// Exact output file (single-file mode). Ignored for multi-file batches
    /// unless it points at an existing directory (then treated as [`output_dir`]).
    pub output: Option<PathBuf>,
    /// Directory for batch outputs (`<stem>_watermarked.<ext>`). Created if missing.
    pub output_dir: Option<PathBuf>,
    pub overwrite: bool,
    pub format: Option<String>,
    pub write_exif: bool,
}

impl OutputOptions {
    pub fn with_exif(mut self, write_exif: bool) -> Self {
        self.write_exif = write_exif;
        self
    }
}

/// Longest preview edge. Small enough that frost+text stay interactive.
pub const PREVIEW_MAX_EDGE: u32 = 960;

/// Downscaled pixels plus original size (so explicit px settings can be scaled).
#[derive(Clone)]
pub struct PreviewSource {
    pub image: DynamicImage,
    pub orig_width: u32,
    pub orig_height: u32,
    pub preview_width: u32,
    pub preview_height: u32,
}

/// Decode once, immediately shrink. RAW/JPEG decode is the expensive part.
pub fn load_preview_source(path: &Path, max_edge: u32) -> AppResult<(PreviewSource, crate::exif::ExifData)> {
    use image::GenericImageView;
    let img = load_image(path)?;
    let (orig_width, orig_height) = img.dimensions();
    let exif = crate::exif::read_exif(path)?;
    let image = downscale_for_preview(&img, max_edge);
    let (preview_width, preview_height) = image.dimensions();
    Ok((
        PreviewSource {
            image,
            orig_width,
            orig_height,
            preview_width,
            preview_height,
        },
        exif,
    ))
}

/// Fast GUI preview: in-memory JPEG, no disk, no EXIF write.
///
/// `source` must already be downscaled (see [`load_preview_source`]). Explicit
/// font/panel pixel sizes are scaled from the original width so the bar matches
/// a full-resolution export. Auto sizes (`font_size` ≤ 16, `border_*` = 0) follow
/// the preview width and stay proportionally identical.
pub fn render_preview_jpeg(
    source: &PreviewSource,
    opts: &WatermarkOpts,
    exif: &crate::exif::ExifData,
    quality: u8,
) -> AppResult<Vec<u8>> {
    let preview_w = source.preview_width.max(1);
    let scaled = scale_opts_for_preview(opts, source.orig_width.max(1), preview_w);
    let out = apply_watermark_in_memory(source.image.clone(), &scaled, exif)?;
    encode_jpeg(&out, quality)
}

pub fn scale_opts_for_preview(opts: &WatermarkOpts, orig_w: u32, preview_w: u32) -> WatermarkOpts {
    let s = preview_w as f32 / orig_w.max(1) as f32;
    if (s - 1.0).abs() < 0.01 {
        return opts.clone();
    }
    let mut o = opts.clone();
    if o.font_size > 16 {
        o.font_size = ((o.font_size as f32) * s).round().clamp(8.0, 80.0) as u32;
    }
    if let Some(b) = o.font_size_brand {
        o.font_size_brand = Some(((b as f32) * s).round().clamp(8.0, 120.0) as u32);
    }
    if o.border_bottom != 0 {
        o.border_bottom = ((o.border_bottom as f32) * s).round().max(1.0) as u32;
    }
    if o.border_side != 0 {
        o.border_side = ((o.border_side as f32) * s).round().max(1.0) as u32;
    }
    o
}

fn downscale_for_preview(img: &DynamicImage, max_edge: u32) -> DynamicImage {
    use image::{imageops::FilterType, GenericImageView};
    let (w, h) = img.dimensions();
    let edge = w.max(h);
    if max_edge == 0 || edge <= max_edge {
        return img.clone();
    }
    let scale = max_edge as f32 / edge as f32;
    let nw = ((w as f32) * scale).round().max(1.0) as u32;
    let nh = ((h as f32) * scale).round().max(1.0) as u32;
    DynamicImage::ImageRgba8(image::imageops::resize(
        &img.to_rgba8(),
        nw,
        nh,
        FilterType::Triangle,
    ))
}

pub fn encode_jpeg(img: &DynamicImage, quality: u8) -> AppResult<Vec<u8>> {
    use image::codecs::jpeg::JpegEncoder;
    let rgb = img.to_rgb8();
    let mut buf = Vec::new();
    JpegEncoder::new_with_quality(&mut buf, quality.clamp(40, 95))
        .encode(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            image::ExtendedColorType::Rgb8,
        )
        .map_err(AppError::ImageError)?;
    Ok(buf)
}

/// Apply frost + text in memory (no I/O). Used by export and preview.
pub fn apply_watermark_in_memory(
    img: DynamicImage,
    opts: &WatermarkOpts,
    exif: &crate::exif::ExifData,
) -> AppResult<DynamicImage> {
    let (effective_font_size, borders) = compute_effective_sizes(&img, opts, exif)?;
    let mut watermarked = DynamicImage::ImageRgba8(img.to_rgba8());
    draw_sony_panel(&mut watermarked, &borders, opts.blur_radius, opts.opacity)?;
    render_sony_watermark(
        &mut watermarked,
        opts,
        effective_font_size,
        exif,
        &borders,
    )?;
    Ok(watermarked)
}

/// Core pipeline: clap-free; used by CLI and GUI.
pub fn add_watermark_with_opts(
    input: &Path,
    output: &Path,
    opts: &WatermarkOpts,
    write_exif: bool,
) -> AppResult<()> {
    let img = load_image(input)?;
    let exif = crate::exif::read_exif(input)?;
    let watermarked = apply_watermark_in_memory(img, opts, &exif)?;
    save_image(&watermarked, output)?;

    if write_exif {
        crate::exif::write_exif(output, &exif)?;
    }

    Ok(())
}

/// Load an image from file, handling NEF/RAW via rawler
fn load_image(path: &Path) -> AppResult<DynamicImage> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    if is_raw_format(&ext) {
        return load_via_rawler(path);
    }

    image::open(path).map_err(|e| AppError::ImageError(e))
}

/// Check if extension is a RAW format
fn is_raw_format(ext: &str) -> bool {
    let ext_lower = ext.to_lowercase();
    matches!(
        ext_lower.as_str(),
        "nef" | "cr2" | "cr3" | "raf" | "orf" | "sr2" | "dng" | "arw" | "raw"
    )
}

/// Load a RAW image via rawler (pure Rust)
fn load_via_rawler(path: &Path) -> AppResult<DynamicImage> {
    let raw_image = rawler::decode_file(path)
        .map_err(|_e| AppError::ImageError(image::ImageError::Unsupported(
            image::error::UnsupportedError::from_format_and_kind(
                image::error::ImageFormatHint::Unknown,
                image::error::UnsupportedErrorKind::Format(image::error::ImageFormatHint::Unknown),
            ),
        )))?;

    let w = raw_image.width as u32;
    let h = raw_image.height as u32;

    // Simple demosaic: convert Bayer to RGB using a naive approach
    let pixels = demosaic_bayer(&raw_image);

    // from_raw returns Option, unwrap since we know the size matches
    let buf = image::ImageBuffer::from_raw(w, h, pixels)
        .ok_or_else(|| AppError::IoError(std::io::Error::new(
            std::io::ErrorKind::Other, "RAW image dimensions mismatch"
        )))?;
    Ok(DynamicImage::ImageRgb8(buf))
}

/// Naive bilinear demosaic from Bayer RAW to RGB8
fn demosaic_bayer(raw: &rawler::RawImage) -> Vec<u8> {
    let w = raw.width as usize;
    let h = raw.height as usize;
    let mut out = vec![0u8; w * h * 3];

    // Get raw data as f32 (normalized to 0-1)
    let data = match &raw.data {
        rawler::rawimage::RawImageData::Integer(v) => {
            v.iter().map(|&x| x as f32 / 65535.0).collect::<Vec<f32>>()
        }
        rawler::rawimage::RawImageData::Float(v) => {
            v.iter().copied().collect::<Vec<f32>>()
        }
    };

    // Simple averaging demosaic (not perfect but functional)
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            // For Bayer, each pixel only has one channel
            // Use simple averaging: R=G=B=raw_value
            let val = data[idx].max(0.0).min(1.0);
            let pi = idx * 3;
            out[pi] = (val * 255.0) as u8;     // R
            out[pi + 1] = (val * 255.0) as u8; // G
            out[pi + 2] = (val * 255.0) as u8; // B
        }
    }

    out
}

/// Resolved panel geometry for the embedded bottom frost bar.
#[derive(Debug, Clone, Copy)]
pub struct BorderSizes {
    pub bottom: u32,
    pub left: u32,
}

/// Compute effective font size and border sizes based on image dimensions
fn compute_effective_sizes(
    img: &DynamicImage,
    opts: &WatermarkOpts,
    exif: &ExifData,
) -> AppResult<(u32, BorderSizes)> {
    use image::GenericImageView;
    let (img_w, _) = img.dimensions();

    let text = exif.format_watermark();

    // Readable type (same ballpark as the original auto scale).
    let effective_font_size = if opts.font_size <= 16 {
        let auto_size = (img_w as f32 / 48.0).round() as u32;
        auto_size.clamp(20, 80)
    } else {
        opts.font_size
    };

    if text.is_empty() && opts.logo.is_none() {
        let bottom = if opts.border_bottom == 0 {
            (effective_font_size as f32 * 2.2).round() as u32
        } else {
            opts.border_bottom
        };
        let left = if opts.border_side == 0 {
            (bottom as f32 * 0.12).round().max(10.0) as u32
        } else {
            opts.border_side
        };
        return Ok((effective_font_size, BorderSizes { bottom, left }));
    }

    let font_bytes = font::load_font_bytes(&opts.font_path)?;
    let font = ab_glyph::FontVec::try_from_vec(font_bytes)
        .map_err(|e| AppError::FontError(e.to_string()))?;

    let scale = PxScale::from(effective_font_size as f32);
    let scaled = font.as_scaled(scale);
    let text_height = scaled.height().abs();
    // Slightly under the old 2.8× bar, still room for two-line right zone
    let auto_bottom = (text_height * 2.35 + 10.0).ceil() as u32;
    let width_floor = ((img_w as f32) * 0.036).round() as u32;
    let width_ceil = ((img_w as f32) * 0.058).round() as u32;
    let auto = auto_bottom
        .max(width_floor)
        .max((effective_font_size as f32 * 2.2).round() as u32)
        .min(width_ceil.max(auto_bottom));

    // 0 = auto; otherwise exact user height
    let bottom = if opts.border_bottom == 0 {
        auto
    } else {
        opts.border_bottom.max(auto_bottom) // don't clip glyphs if user -H is too small
    };
    let left = if opts.border_side == 0 {
        (bottom as f32 * 0.12).round().clamp(10.0, 36.0) as u32
    } else {
        opts.border_side
    };

    Ok((effective_font_size, BorderSizes { bottom, left }))
}

/// Draw a full-width frosted-glass panel embedded in the bottom of the image.
///
/// Pipeline (opaque RGB — JPEG-safe):
/// 1. Sample the panel region (+ a little above for blur bleed)
/// 2. Approximate a large-radius blur via downscale → blur → upscale
/// 3. Mix a cool dark wash over the blur (`opacity` controls wash strength)
/// 4. Soft-fade the top edge into the original photo
/// 5. Add a thin top hairline highlight
fn draw_sony_panel(
    img: &mut DynamicImage,
    borders: &BorderSizes,
    blur_radius: u32,
    opacity: f32,
) -> AppResult<()> {
    use image::{imageops::FilterType, GenericImage, GenericImageView};

    let (img_w, img_h) = img.dimensions();
    let panel_h = borders.bottom.max(1).min(img_h);
    if panel_h == 0 || img_w == 0 {
        return Ok(());
    }
    let panel_y = img_h - panel_h;

    // Extra rows above the panel so the blur can bleed content from above
    let pad = (panel_h / 2).max(12);
    let sample_y = panel_y.saturating_sub(pad);
    let sample_h = img_h - sample_y;

    // Only copy the bottom strip — avoid cloning a full 20–30MP frame.
    let sample = img.crop_imm(0, sample_y, img_w, sample_h).to_rgba8();

    // Sigma scales with panel height; `--blur-radius` (default 3) is a multiplier.
    // Frosted glass needs a large effective radius — panel_h * ~1.2 is a good baseline.
    let base_sigma = (panel_h as f32 * 1.2).clamp(24.0, 120.0);
    let sigma = if blur_radius == 0 {
        0.0
    } else {
        base_sigma * (blur_radius as f32 / 3.0).clamp(0.2, 5.0)
    };

    let blurred = if sigma > 0.0 {
        // One downscale → blur → upscale pass (was two; ~2× cheaper on large photos).
        // Cap working width so 4K/6K portraits stay responsive.
        let max_work_w = 960.0_f32;
        let scale = ((img_w as f32) / max_work_w)
            .max(sigma / 2.5)
            .clamp(4.0, 32.0);
        let small_w = ((img_w as f32) / scale).round().max(1.0) as u32;
        let small_h = ((sample_h as f32) / scale).round().max(1.0) as u32;
        let small = image::imageops::resize(&sample, small_w, small_h, FilterType::Triangle);
        let small_sigma = (sigma / scale).clamp(1.0, 8.0);
        let blurred_small = image::imageops::blur(&small, small_sigma);
        image::imageops::resize(&blurred_small, img_w, sample_h, FilterType::Triangle)
    } else {
        sample
    };

    // Cool dark wash — opacity maps to wash strength. Strong enough for white
    // text, light enough that blurred scene color still shows through.
    let wash = [10u8, 12, 18];
    let wash_strength = (opacity.clamp(0.0, 1.0) * 0.45).clamp(0.18, 0.60);

    // Very short feather — frosted glass has a defined top edge, not a veil
    let fade_h = (panel_h as f32 * 0.08).clamp(2.0, 8.0);

    for y in 0..panel_h {
        let gy = panel_y + y;

        // smoothstep fade: 0 at panel top → 1 deeper into the bar
        let fade = {
            let t = (y as f32 / fade_h).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };

        let src_y = (pad + y).min(blurred.height().saturating_sub(1));

        // 1px-ish top hairline + a slightly brighter first rows (glass rim)
        let highlight = if y == 0 {
            0.28
        } else if y == 1 {
            0.12
        } else if y == 2 {
            0.05
        } else {
            0.0
        };

        for x in 0..img_w {
            let orig = img.get_pixel(x, gy).0;
            let b = blurred.get_pixel(x.min(blurred.width() - 1), src_y).0;

            // Mild saturation boost on the blur so color blobs stay vivid under wash
            let avg = (b[0] as f32 + b[1] as f32 + b[2] as f32) / 3.0;
            let sat = 1.15f32;

            let mut frost = [0u8; 3];
            for c in 0..3 {
                let vivid = (avg + (b[c] as f32 - avg) * sat).clamp(0.0, 255.0);
                let mixed = vivid * (1.0 - wash_strength) + wash[c] as f32 * wash_strength;
                frost[c] = (mixed * (1.0 - highlight) + 245.0 * highlight)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }

            let mut out = [0u8; 4];
            for c in 0..3 {
                out[c] = (orig[c] as f32 * (1.0 - fade) + frost[c] as f32 * fade)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
            out[3] = 255; // always opaque — JPEG ignores alpha
            img.put_pixel(x, gy, Rgba(out));
        }
    }

    Ok(())
}

/// Candidate filenames for a brand logo (checked in cwd / next to input).
fn brand_logo_filenames(make: &str) -> Vec<String> {
    let label = brand_label(make);
    let mut names = Vec::new();
    let push = |names: &mut Vec<String>, s: &str| {
        if s.is_empty() {
            return;
        }
        for ext in ["png", "webp", "PNG", "jpg", "jpeg"] {
            names.push(format!("{}.{}", s, ext));
        }
    };
    push(&mut names, &label);
    push(&mut names, &label.to_ascii_lowercase());
    // Common EXIF make strings
    if !make.is_empty() {
        let first = make.split_whitespace().next().unwrap_or(make);
        push(&mut names, first);
        push(&mut names, &first.to_ascii_lowercase());
    }
    // Nikon yellow icon in repo root is the canonical test asset
    if label.eq_ignore_ascii_case("nikon") {
        names.insert(0, "Nikon.png".into());
    }
    names
}

/// Resolve logo path: --logo wins, else search brand-named files near CWD.
fn resolve_logo_path(explicit: Option<&Path>, make: &str) -> Option<std::path::PathBuf> {
    if let Some(p) = explicit {
        if p.exists() {
            return Some(p.to_path_buf());
        }
    }
    let names = brand_logo_filenames(make);
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd);
    }
    // Also try next to the running binary (release layouts)
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.to_path_buf());
        }
    }
    for dir in dirs {
        for name in &names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Draw a logo centered in a box.
/// `preferred_h` tracks body/brand type size so the mark stays readable.
fn draw_logo_in_box(
    img: &mut DynamicImage,
    logo: &DynamicImage,
    box_x: u32,
    box_y: u32,
    box_w: u32,
    box_h: u32,
    preferred_h: u32,
    tint: Option<Rgba<u8>>,
) {
    use image::{imageops::FilterType, GenericImage, GenericImageView};

    if box_w == 0 || box_h == 0 {
        return;
    }
    let (lw, lh) = logo.dimensions();
    if lw == 0 || lh == 0 {
        return;
    }

    // Prefer type-matched size; fall back to most of the panel
    let from_panel = ((box_h as f32) * 0.78).round() as u32;
    let target_h = preferred_h.max(from_panel).max(16);
    let target_h = target_h.min(box_h.saturating_sub(2).max(1));
    let scale = target_h as f32 / lh as f32;
    let target_w = ((lw as f32) * scale).round().max(1.0) as u32;
    let target_w = target_w.min(box_w.saturating_sub(4).max(1));

    let resized = logo.resize(target_w, target_h, FilterType::Lanczos3).to_rgba8();
    let (rw, rh) = (resized.width(), resized.height());
    let dst_x = box_x + box_w.saturating_sub(rw) / 2;
    let dst_y = box_y + box_h.saturating_sub(rh) / 2;

    let (img_w, img_h) = img.dimensions();
    for y in 0..rh {
        for x in 0..rw {
            let gx = dst_x + x;
            let gy = dst_y + y;
            if gx >= img_w || gy >= img_h {
                continue;
            }
            let src = *resized.get_pixel(x, y);
            if src[3] < 8 {
                continue;
            }
            let fg = if let Some(t) = tint {
                // Use source alpha (and mild luminance) as mask
                let lum = (src[0] as u16 + src[1] as u16 + src[2] as u16) / 3;
                let a = ((src[3] as u16 * lum.max(32) as u16) / 255).min(255) as u8;
                Rgba([t[0], t[1], t[2], a])
            } else {
                src
            };
            let bg = img.get_pixel(gx, gy);
            let blended = blend_pixels(&fg, fg[3], &bg);
            img.put_pixel(gx, gy, blended);
        }
    }
}

/// Map camera Make → display brand for the center zone
fn brand_label(make: &str) -> String {
    let m = make.to_ascii_lowercase();
    if m.contains("sony") {
        "SONY".into()
    } else if m.contains("canon") {
        "Canon".into()
    } else if m.contains("nikon") {
        "Nikon".into()
    } else if m.contains("fujifilm") || m.contains("fuji") {
        "FUJIFILM".into()
    } else if m.contains("panasonic") || m.contains("lumix") {
        "LUMIX".into()
    } else if m.contains("olympus") || m.contains("om system") || m.contains("omsystem") {
        "OM SYSTEM".into()
    } else if m.contains("leica") {
        "LEICA".into()
    } else if m.contains("hasselblad") {
        "HASSELBLAD".into()
    } else if m.contains("ricoh") || m.contains("pentax") {
        "RICOH".into()
    } else if m.contains("apple") {
        "Apple".into()
    } else if !make.is_empty() {
        make.to_string()
    } else {
        String::new()
    }
}

fn format_date_display_clean(date: &str) -> String {
    // "2026:03:16 18:40:32" → "2026.03.16 18:40:32"
    if date.len() >= 19 {
        format!(
            "{}.{}.{} {}",
            &date[0..4],
            &date[5..7],
            &date[8..10],
            &date[11..19]
        )
    } else if date.len() >= 10 && date.as_bytes().get(4) == Some(&b':') {
        format!("{}.{}.{}", &date[0..4], &date[5..7], &date[8..10])
    } else {
        date.to_string()
    }
}

/// Render Sony-style three-zone watermark:
///   left  → camera model
///   center → brand (serif / custom)
///   right → exposure params (line 1) + date (line 2)
fn render_sony_watermark(
    img: &mut DynamicImage,
    opts: &WatermarkOpts,
    font_size: u32,
    exif: &ExifData,
    borders: &BorderSizes,
) -> AppResult<()> {
    let body_bytes = font::load_font_bytes(&opts.font_path)?;
    let body_font = ab_glyph::FontVec::try_from_vec(body_bytes)
        .map_err(|e| AppError::FontError(format!("Body font: {}", e)))?;

    let brand_bytes = font::load_font_bytes(&opts.font_brand_path)?;
    let brand_font = ab_glyph::FontVec::try_from_vec(brand_bytes)
        .map_err(|e| AppError::FontError(format!("Brand font: {}", e)))?;

    use image::GenericImageView;
    let (img_w, img_h) = img.dimensions();

    let make = exif.make.as_deref().unwrap_or("");
    let model = exif.model.as_deref().unwrap_or("");
    let lens = exif.lens_model.as_deref().unwrap_or("");
    let aperture = exif.f_number.as_deref().unwrap_or("");
    let shutter = exif.exposure_time.as_deref().unwrap_or("");
    let iso = exif.iso_speed.as_deref().unwrap_or("");
    let focal_length = exif.focal_length.as_deref().unwrap_or("");
    let date = exif.date_time_original.as_deref().unwrap_or("");

    // Left: prefer model only (Sony-style); fall back to make
    let left_text = if !model.is_empty() {
        model.to_string()
    } else if !make.is_empty() {
        make.to_string()
    } else {
        String::new()
    };

    let center_text = brand_label(make);

    // Right line 1: focal · aperture · shutter · ISO  (lens optional if short)
    let mut params: Vec<String> = Vec::new();
    if !focal_length.is_empty() {
        let num = focal_length.split(' ').next().unwrap_or(focal_length);
        params.push(format!("{}mm", num));
    }
    if !aperture.is_empty() {
        params.push(format!("f/{}", aperture));
    }
    if !shutter.is_empty() {
        params.push(crate::exif::format_shutter_speed_display(shutter));
    }
    if !iso.is_empty() {
        params.push(format!("ISO{}", iso));
    }
    // Include short lens hint when there's room conceptually; keep compact
    if params.is_empty() && !lens.is_empty() {
        params.push(lens.to_string());
    }
    let right_line1 = params.join(" ");
    let right_line2 = if !date.is_empty() {
        format_date_display_clean(date)
    } else if !lens.is_empty() && !params.is_empty() {
        lens.to_string()
    } else {
        String::new()
    };

    let logo_path = resolve_logo_path(opts.logo.as_deref(), make);
    let logo_img = match logo_path.as_ref() {
        Some(p) => match image::open(p) {
            Ok(im) => Some(im),
            Err(e) => {
                eprintln!("Warning: failed to load logo {}: {}", p.display(), e);
                None
            }
        },
        None => None,
    };

    if left_text.is_empty()
        && center_text.is_empty()
        && right_line1.is_empty()
        && right_line2.is_empty()
        && logo_img.is_none()
    {
        return Ok(());
    }

    let panel_h = borders.bottom;
    let panel_y = img_h - panel_h;
    let pad_x = borders.left.max(12);

    // Zone geometry: left ~30%, center ~40%, right ~30% (within side padding)
    let content_w = img_w.saturating_sub(pad_x * 2);
    let z_left_x = pad_x;
    let z_left_w = (content_w as f32 * 0.30) as u32;
    let z_center_x = pad_x + (content_w as f32 * 0.30) as u32;
    let z_center_w = (content_w as f32 * 0.40) as u32;
    let z_right_x = pad_x + (content_w as f32 * 0.70) as u32;
    let z_right_w = img_w.saturating_sub(z_right_x + pad_x);

    // Size type from the panel so glyphs fill the bar (not tiny floating text).
    // Left model quieter than params/logo (~36% of panel).
    let base = font_size as f32;
    let mut left_px = (panel_h as f32 * 0.36).clamp(base * 0.7, panel_h as f32 * 0.40);
    let mut brand_px = opts
        .font_size_brand
        .map(|s| s as f32)
        .unwrap_or((panel_h as f32 * 0.62).max(base * 1.3))
        .min(panel_h as f32 * 0.78);
    let mut right_px = (panel_h as f32 * 0.40).max(base).min(panel_h as f32 * 0.46);

    let mut body_scale = scale_for_visual_height(&body_font, left_px);
    let mut brand_scale = scale_for_visual_height(&brand_font, brand_px);
    let mut right_scale = scale_for_visual_height(&body_font, right_px);

    // Shrink until the line fits the zone. Portrait frames are narrow; a 90%
    // floor left params like "… ISO800" spilling past the right edge.
    let fit = |font: &ab_glyph::FontVec, text: &str, scale: &mut PxScale, max_w: f32, px: &mut f32| {
        if text.is_empty() || max_w <= 1.0 {
            return;
        }
        let floor = 11.0_f32;
        let mut guard = 0;
        while *px > floor && scaled_glyphs_total_width(font, text, *scale) > max_w && guard < 48 {
            *px *= 0.92;
            *scale = scale_for_visual_height(font, *px);
            guard += 1;
        }
    };

    fit(
        &body_font,
        &left_text,
        &mut body_scale,
        z_left_w as f32 * 0.95,
        &mut left_px,
    );
    fit(
        &brand_font,
        &center_text,
        &mut brand_scale,
        z_center_w as f32 * 0.95,
        &mut brand_px,
    );
    fit(
        &body_font,
        &right_line1,
        &mut right_scale,
        z_right_w as f32 * 0.95,
        &mut right_px,
    );
    let mut date_px = (right_px * 0.78).max(14.0);
    let mut right_date_scale = scale_for_visual_height(&body_font, date_px);
    fit(
        &body_font,
        &right_line2,
        &mut right_date_scale,
        z_right_w as f32 * 0.95,
        &mut date_px,
    );
    let body_px_mut = left_px;
    let brand_px_mut = brand_px;

    let text_color = &opts.text_color;
    let shadow = Rgba([0, 0, 0, 255]);

    if !left_text.is_empty() {
        draw_text_in_box(
            img,
            &body_font,
            &left_text,
            body_scale,
            z_left_x,
            panel_y,
            z_left_w,
            panel_h,
            text_color,
            &shadow,
            TextAlignment::Left,
        );
    }

    // Center: prefer brand logo; fall back to brand text
    if let Some(ref logo) = logo_img {
        let tint = if opts.logo_tint {
            Some(*text_color)
        } else {
            None
        };
        // Logo fills nearly the full panel (source asset sharpness still limits clarity)
        let logo_h = ((panel_h as f32) * 0.90)
            .max(brand_px_mut)
            .max(body_px_mut * 1.2)
            .round() as u32;
        draw_logo_in_box(
            img,
            logo,
            z_center_x,
            panel_y,
            z_center_w,
            panel_h,
            logo_h,
            tint,
        );
    } else if !center_text.is_empty() {
        draw_text_in_box(
            img,
            &brand_font,
            &center_text,
            brand_scale,
            z_center_x,
            panel_y,
            z_center_w,
            panel_h,
            text_color,
            &shadow,
            TextAlignment::Center,
        );
    }

    if !right_line1.is_empty() || !right_line2.is_empty() {
        draw_two_line_in_box(
            img,
            &body_font,
            &right_line1,
            &right_line2,
            right_scale,
            right_date_scale,
            z_right_x,
            panel_y,
            z_right_w,
            panel_h,
            text_color,
            &shadow,
            TextAlignment::Right,
        );
    }

    Ok(())
}

/// Single-line text in a box, vertically centered (baseline-correct), with shadow
fn draw_text_in_box(
    img: &mut DynamicImage,
    font: &ab_glyph::FontVec,
    text: &str,
    scale: PxScale,
    box_x: u32,
    box_y: u32,
    box_w: u32,
    box_h: u32,
    text_color: &Rgba<u8>,
    shadow: &Rgba<u8>,
    alignment: TextAlignment,
) {
    if text.is_empty() || box_w == 0 || box_h == 0 {
        return;
    }
    let text_w = scaled_glyphs_total_width(font, text, scale);
    let (ink_min_y, ink_max_y, _h) = latin_cap_bounds(font, scale);
    let ink_center = (ink_min_y + ink_max_y) * 0.5;
    let max_x = box_x as f32 + box_w as f32;

    let start_x = match alignment {
        TextAlignment::Left => box_x as f32,
        TextAlignment::Center => {
            if text_w >= box_w as f32 {
                box_x as f32
            } else {
                box_x as f32 + (box_w as f32 - text_w) * 0.5
            }
        }
        TextAlignment::Right => (max_x - text_w).clamp(box_x as f32, max_x),
    };
    // Baseline so Latin ink is vertically centered in the panel
    let box_center = box_y as f32 + box_h as f32 * 0.5;
    let baseline = box_center - ink_center;

    draw_text_run(img, font, text, scale, start_x + 1.0, baseline + 1.0, shadow);
    draw_text_run(img, font, text, scale, start_x, baseline, text_color);
}

/// Two-line block (params + date), vertically centered as a group
fn draw_two_line_in_box(
    img: &mut DynamicImage,
    font: &ab_glyph::FontVec,
    line1: &str,
    line2: &str,
    scale1: PxScale,
    scale2: PxScale,
    box_x: u32,
    box_y: u32,
    box_w: u32,
    box_h: u32,
    text_color: &Rgba<u8>,
    shadow: &Rgba<u8>,
    alignment: TextAlignment,
) {
    if box_w == 0 || box_h == 0 {
        return;
    }
    let (min1, max1, h1) = if line1.is_empty() {
        (0.0, 0.0, 0.0)
    } else {
        latin_cap_bounds(font, scale1)
    };
    let (min2, max2, h2) = if line2.is_empty() {
        (0.0, 0.0, 0.0)
    } else {
        latin_cap_bounds(font, scale2)
    };
    let gap = if h1 > 0.0 && h2 > 0.0 {
        (h1 * 0.16).clamp(2.0, 8.0)
    } else {
        0.0
    };
    let block_h = h1 + gap + h2;
    let block_top = box_y as f32 + ((box_h as f32 - block_h) * 0.5).max(0.0);

    let place_x = |text: &str, scale: PxScale| -> f32 {
        let tw = scaled_glyphs_total_width(font, text, scale);
        let max_x = box_x as f32 + box_w as f32;
        match alignment {
            TextAlignment::Left => box_x as f32,
            TextAlignment::Center => {
                if tw >= box_w as f32 {
                    box_x as f32
                } else {
                    box_x as f32 + (box_w as f32 - tw) * 0.5
                }
            }
            // Keep the right edge inside the box even if still slightly wide
            TextAlignment::Right => (max_x - tw).clamp(box_x as f32, max_x),
        }
    };

    if !line1.is_empty() {
        // baseline so ink_min sits at block_top
        let baseline = block_top - min1;
        let x = place_x(line1, scale1);
        let _ = max1;
        draw_text_run(img, font, line1, scale1, x + 1.0, baseline + 1.0, shadow);
        draw_text_run(img, font, line1, scale1, x, baseline, text_color);
    }
    if !line2.is_empty() {
        let baseline = block_top + h1 + gap - min2;
        let x = place_x(line2, scale2);
        let _ = max2;
        // Slightly dimmer secondary line
        let dim = Rgba([
            (text_color[0] as f32 * 0.82) as u8,
            (text_color[1] as f32 * 0.82) as u8,
            (text_color[2] as f32 * 0.82) as u8,
            text_color[3],
        ]);
        draw_text_run(img, font, line2, scale2, x + 1.0, baseline + 1.0, shadow);
        draw_text_run(img, font, line2, scale2, x, baseline, &dim);
    }
}

fn draw_text_run(
    img: &mut DynamicImage,
    font: &ab_glyph::FontVec,
    text: &str,
    scale: PxScale,
    start_x: f32,
    baseline: f32,
    color: &Rgba<u8>,
) {
    use image::GenericImageView;
    let (img_w, img_h) = img.dimensions();
    let scaled = font.as_scaled(scale);
    let mut cursor_x = start_x;

    for c in text.chars() {
        let gid = scaled.glyph_id(c);
        let advance = scaled.h_advance(gid);
        let glyph = gid.with_scale_and_position(scale, point(cursor_x, baseline));
        cursor_x += advance;

        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|lx, ly, alpha| {
                let gx = lx as f32 + bounds.min.x;
                let gy = ly as f32 + bounds.min.y;
                if gx >= 0.0 && gy >= 0.0 && gx < img_w as f32 && gy < img_h as f32 {
                    let fg_alpha = (alpha.min(1.0) * 255.0) as u8;
                    let existing = buf_get(img, gx as u32, gy as u32);
                    let blended = blend_pixels(color, fg_alpha, &existing);
                    buf_put(img, gx as u32, gy as u32, blended);
                }
            });
        }
    }
}

/// Alignment mode for text rendering
#[derive(Debug, Clone, Copy)]
enum TextAlignment {
    Left,
    Center,
    Right,
}

/// Ink bounds of Latin 'H' relative to baseline y=0: (min_y, max_y, height).
fn latin_cap_bounds(font: &ab_glyph::FontVec, scale: PxScale) -> (f32, f32, f32) {
    let scaled = font.as_scaled(scale);
    let gid = scaled.glyph_id('H');
    let glyph = gid.with_scale_and_position(scale, point(0.0, 0.0));
    if let Some(outlined) = font.outline_glyph(glyph) {
        let b = outlined.px_bounds();
        let h = (b.max.y - b.min.y).abs();
        if h > 1.0 {
            return (b.min.y, b.max.y, h);
        }
    }
    let h = scaled.height().abs() * 0.7;
    (-h, 0.0, h)
}

fn latin_cap_height(font: &ab_glyph::FontVec, scale: PxScale) -> f32 {
    latin_cap_bounds(font, scale).2
}

/// Build a PxScale so Latin caps (probe 'H') render at ~`desired_px` tall.
/// CJK fonts pack Latin smaller in the em square — raw PxScale under-sizes them.
fn scale_for_visual_height(font: &ab_glyph::FontVec, desired_px: f32) -> PxScale {
    if desired_px <= 1.0 {
        return PxScale::from(desired_px);
    }
    let probe = PxScale::from(desired_px);
    let h = latin_cap_height(font, probe);
    if h > 1.0 {
        PxScale::from(desired_px * (desired_px / h))
    } else {
        PxScale::from(desired_px * 1.45)
    }
}

/// Get pixel from DynamicImage
fn buf_get(img: &DynamicImage, x: u32, y: u32) -> Rgba<u8> {
    match img {
        DynamicImage::ImageRgba8(b) => *b.get_pixel(x, y),
        _ => Rgba([0, 0, 0, 0]),
    }
}

/// Set pixel on DynamicImage (returns new image)
fn buf_put(img: &mut DynamicImage, x: u32, y: u32, color: Rgba<u8>) {
    match img {
        DynamicImage::ImageRgba8(b) => b.put_pixel(x, y, color),
        _ => {}
    }
}

/// Calculate total width of all glyphs in text at given scale
fn scaled_glyphs_total_width(font: &ab_glyph::FontVec, text: &str, scale: PxScale) -> f32 {
    let scaled = font.as_scaled(scale);
    let mut total = 0.0f32;
    for c in text.chars() {
        let gid = scaled.glyph_id(c);
        total += scaled.h_advance(gid);
    }
    total
}

/// Blend a foreground pixel with alpha over a background pixel
fn blend_pixels(fg: &Rgba<u8>, fg_alpha: u8, bg: &Rgba<u8>) -> Rgba<u8> {
    let fg_a = fg_alpha as f32 / 255.0;
    let bg_a = bg[3] as f32 / 255.0;

    let out_a = fg_a + bg_a * (1.0 - fg_a);
    let mut out = [0u8; 4];

    for c in 0..3 {
        out[c] = ((fg[c] as f32 * fg_a + bg[c] as f32 * bg_a * (1.0 - fg_a))
            / out_a
            .max(0.001)) as u8;
    }
    out[3] = (out_a * 255.0) as u8;

    Rgba(out)
}

/// Save image in the appropriate format
fn save_image(img: &DynamicImage, path: &Path) -> AppResult<()> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("jpg")
        .to_lowercase();

    match ext.as_str() {
        "jpg" | "jpeg" => {
            use image::codecs::jpeg::JpegEncoder;
            let rgb = img.to_rgb8();
            let mut buf = Vec::new();
            JpegEncoder::new_with_quality(&mut buf, 100u8)
                .encode(rgb.as_raw(), rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8)
                .map_err(|e| AppError::ImageError(e))?;
            std::fs::write(path, &buf)
                .map_err(|e| AppError::IoError(e))
        }
        "png" => img
            .clone()
            .save(path)
            .map_err(|e| AppError::ImageError(e)),
        "webp" => img
            .clone()
            .save_with_format(path, image::ImageFormat::WebP)
            .map_err(|e| AppError::ImageError(e)),
        "gif" => img
            .clone()
            .save(path)
            .map_err(|e| AppError::ImageError(e)),
        "bmp" => img
            .clone()
            .save(path)
            .map_err(|e| AppError::ImageError(e)),
        "tiff" | "tif" => img
            .clone()
            .save(path)
            .map_err(|e| AppError::ImageError(e)),
        _ => img
            .clone()
            .save(path)
            .map_err(|e| AppError::ImageError(e)),
    }
}
