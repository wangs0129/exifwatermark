use std::path::Path;

use ab_glyph::{point, Font, PxScale, ScaleFont};
use image::{DynamicImage, ImageBuffer, Rgba};

use crate::cli::AddArgs;
use crate::error::{AppError, AppResult};
use crate::exif::ExifData;
use crate::font;

/// Watermark options extracted from CLI args
pub struct WatermarkOpts {
    pub border_bottom: u32,
    pub border_top: Option<u32>,
    pub border_left: u32,
    pub border_right: u32,
    pub font_path: std::path::PathBuf,
    pub font_brand_path: std::path::PathBuf,
    pub font_size: u32,
    pub font_size_brand: Option<u32>,
    /// Explicit logo path from --logo (auto-resolve happens later with EXIF make)
    pub logo: Option<std::path::PathBuf>,
    pub logo_tint: bool,
    #[allow(dead_code)]
    pub bg_color: Rgba<u8>,
    pub text_color: Rgba<u8>,
    #[allow(dead_code)]
    pub opacity: f32,
    pub blur_radius: u32,
}

impl WatermarkOpts {
    /// Parse hex color string to Rgba
    pub(crate) fn parse_hex_color(hex: &str) -> AppResult<Rgba<u8>> {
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

    /// Create WatermarkOpts from CLI AddArgs
    pub fn from_args(args: &AddArgs) -> AppResult<Self> {
        let font_path = font::resolve_font(args.font.as_deref())?;
        let font_brand_path =
            font::resolve_brand_font(args.font_brand.as_deref(), &font_path)?;
        let bg_color = Self::parse_hex_color(&args.color)?;
        let text_color = Self::parse_hex_color(&args.text_color)?;

        let border_bottom = args.border_height; // 0 = auto (resolved later)
        let border_top = args.border_top;
        let border_side = args.border_side.unwrap_or(0); // 0 = auto from bottom

        Ok(WatermarkOpts {
            border_bottom,
            border_top,
            border_left: border_side,
            border_right: border_side,
            font_path,
            font_brand_path,
            font_size: args.font_size,
            font_size_brand: args.font_size_brand,
            logo: args.logo.clone(),
            logo_tint: args.logo_tint,
            bg_color,
            text_color,
            opacity: args.opacity,
            blur_radius: args.blur_radius,
        })
    }
}

/// Main function to add watermark to an image
pub fn add_watermark(input: &Path, output: &Path, args: &AddArgs) -> AppResult<()> {
    let opts = WatermarkOpts::from_args(args)?;

    // 1. Load the image
    let img = load_image(input)?;

    // 2. Read EXIF data
    let exif = crate::exif::read_exif(input)?;

    // 3. Compute effective font size and border heights
    let (effective_font_size, borders) = compute_effective_sizes(&img, &opts, &exif)?;

    // 4. Apply frosted glass panel (embed within image, no size change)
    let mut watermarked = DynamicImage::ImageRgba8(img.to_rgba8());

    // 5. Draw Sony-style frosted glass panel (full-width rectangle)
    draw_sony_panel(&mut watermarked, &borders, opts.blur_radius, opts.opacity)?;

    // 6. Render watermark text in three-zone layout
    render_sony_watermark(
        &mut watermarked,
        &opts,
        effective_font_size,
        &exif,
        &borders,
    )?;

    // 6. Save the output image
    save_image(&watermarked, output)?;

    // 7. Write EXIF data if requested
    if args.exif {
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

fn clamp_f32(v: f32) -> u8 {
    if v < 0.0 { 0 } else if v > 255.0 { 255 } else { v as u8 }
}

#[derive(Debug, Clone)]
pub struct BorderSizes {
    pub top: u32,
    pub bottom: u32,
    pub left: u32,
    pub right: u32,
}

/// Apply frosted glass effect to borders
fn apply_frosted_borders(
    img: &DynamicImage,
    borders: &BorderSizes,
    blur_radius: u32,
) -> AppResult<DynamicImage> {
    use image::{GenericImageView, GenericImage};

    let (w, h) = img.dimensions();
    let new_w = w + borders.left + borders.right;
    let new_h = h + borders.top + borders.bottom;

    let mut buf = ImageBuffer::new(new_w, new_h);

    // If no blur, use solid color
    if blur_radius == 0 {
        let frost_color = Rgba([30, 35, 45, 200]);
        for y in 0..borders.top {
            for x in 0..new_w {
                buf.put_pixel(x, y, frost_color);
            }
        }
        for y in (new_h - borders.bottom)..new_h {
            for x in 0..new_w {
                buf.put_pixel(x, y, frost_color);
            }
        }
        for y in borders.top..(new_h - borders.bottom) {
            for x in 0..borders.left {
                buf.put_pixel(x, y, frost_color);
            }
        }
        for y in borders.top..(new_h - borders.bottom) {
            for x in (new_w - borders.right)..new_w {
                buf.put_pixel(x, y, frost_color);
            }
        }
    } else {
        // Copy original image
        for y in 0..h {
            for x in 0..w {
                let color = img.get_pixel(x, y);
                buf.put_pixel(x + borders.left, y + borders.top, color);
            }
        }

        // Pre-compute blur regions to minimize redundant operations
        let mut top_blur = None;
        let mut bottom_blur = None;
        let mut left_blur = None;
        let mut right_blur = None;

        // Top border: blur top portion
        if borders.top > 0 {
            let blur_h = (borders.top as f32 * 1.5).max(blur_radius as f32 * 2.0) as u32;
            let cropped = img.clone().crop(0, 0, w, blur_h.min(h));
            top_blur = Some((image::imageops::blur(&cropped, blur_radius as f32), blur_h));
        }

        // Bottom border: blur bottom portion
        if borders.bottom > 0 {
            let blur_h = (borders.bottom as f32 * 1.5).max(blur_radius as f32 * 2.0) as u32;
            let start_y = h.saturating_sub(blur_h);
            let cropped = img.clone().crop(0, start_y, w, blur_h.min(h.saturating_sub(start_y)));
            bottom_blur = Some((image::imageops::blur(&cropped, blur_radius as f32), blur_h));
        }

        // Left border: blur left portion
        if borders.left > 0 {
            let blur_w = (borders.left as f32 * 1.5).max(blur_radius as f32 * 2.0) as u32;
            let cropped = img.clone().crop(0, 0, blur_w.min(w), h);
            left_blur = Some((image::imageops::blur(&cropped, blur_radius as f32), blur_w));
        }

        // Right border: blur right portion
        if borders.right > 0 {
            let blur_w = (borders.right as f32 * 1.5).max(blur_radius as f32 * 2.0) as u32;
            let start_x = w.saturating_sub(blur_w);
            let cropped = img.clone().crop(start_x, 0, blur_w.min(w.saturating_sub(start_x)), h);
            right_blur = Some((image::imageops::blur(&cropped, blur_radius as f32), blur_w));
        }

        // Render top border
        if let Some((blurred, blur_h)) = top_blur {
            for y in 0..borders.top {
                for x in 0..new_w {
                    let src_y = ((y as f32 / borders.top as f32) * blur_h as f32)
                        .min(blur_h as f32 - 1.0) as u32;
                    let color = blurred.get_pixel(x % w, src_y);
                    buf.put_pixel(x, y, *color);
                }
            }
        }

        // Render bottom border
        if let Some((blurred, blur_h)) = bottom_blur {
            for y in (new_h - borders.bottom)..new_h {
                for x in 0..new_w {
                    let offset = new_h - y;
                    let src_y = ((offset as f32 / borders.bottom as f32) * blur_h as f32)
                        .min(blur_h as f32 - 1.0) as u32;
                    let color = blurred.get_pixel(x % w, blur_h - 1 - src_y);
                    buf.put_pixel(x, y, *color);
                }
            }
        }

        // Render left border
        if let Some((blurred, blur_w)) = left_blur {
            for y in borders.top..(new_h - borders.bottom) {
                for x in 0..borders.left {
                    let src_x = ((x as f32 / borders.left as f32) * blur_w as f32)
                        .min(blur_w as f32 - 1.0) as u32;
                    let color = blurred.get_pixel(src_x, y - borders.top);
                    buf.put_pixel(x, y, *color);
                }
            }
        }

        // Render right border
        if let Some((blurred, blur_w)) = right_blur {
            for y in borders.top..(new_h - borders.bottom) {
                for x in (new_w - borders.right)..new_w {
                    let offset = new_w - x;
                    let src_x = ((offset as f32 / borders.right as f32) * blur_w as f32)
                        .min(blur_w as f32 - 1.0) as u32;
                    let color = blurred.get_pixel(blur_w - 1 - src_x, y - borders.top);
                    buf.put_pixel(x, y, *color);
                }
            }
        }
    }

    Ok(DynamicImage::ImageRgba8(buf))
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
        let side = if opts.border_left == 0 {
            (bottom as f32 * 0.12).round().max(10.0) as u32
        } else {
            opts.border_left
        };
        return Ok((
            effective_font_size,
            BorderSizes {
                top: opts.border_top.unwrap_or(0),
                bottom,
                left: side,
                right: side,
            },
        ));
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
    let top = opts.border_top.unwrap_or(0);
    let side = if opts.border_left == 0 {
        (bottom as f32 * 0.12).round().clamp(10.0, 36.0) as u32
    } else {
        opts.border_left
    };

    Ok((
        effective_font_size,
        BorderSizes {
            top,
            bottom,
            left: side,
            right: side,
        },
    ))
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

    let rgba = img.to_rgba8();
    let sample = image::imageops::crop_imm(&rgba, 0, sample_y, img_w, sample_h).to_image();

    // Sigma scales with panel height; `--blur-radius` (default 3) is a multiplier.
    // Frosted glass needs a large effective radius — panel_h * ~1.2 is a good baseline.
    let base_sigma = (panel_h as f32 * 1.2).clamp(24.0, 120.0);
    let sigma = if blur_radius == 0 {
        0.0
    } else {
        base_sigma * (blur_radius as f32 / 3.0).clamp(0.2, 5.0)
    };

    let blurred = if sigma > 0.0 {
        // Large-radius frosted look: aggressive downscale → blur → upscale
        // (cheaper than a huge Gaussian, and reads more like glass)
        let scale = (sigma / 2.5).clamp(4.0, 20.0);
        let small_w = ((img_w as f32) / scale).round().max(1.0) as u32;
        let small_h = ((sample_h as f32) / scale).round().max(1.0) as u32;
        let small = image::imageops::resize(&sample, small_w, small_h, FilterType::Triangle);
        let small_sigma = (sigma / scale).clamp(1.2, 10.0);
        let blurred_small = image::imageops::blur(&small, small_sigma);
        // Second pass at half-res for smoother frost
        let mid_w = ((img_w as f32) / (scale * 0.45).max(2.0)).round().max(1.0) as u32;
        let mid_h = ((sample_h as f32) / (scale * 0.45).max(2.0)).round().max(1.0) as u32;
        let mid = image::imageops::resize(&blurred_small, mid_w, mid_h, FilterType::Triangle);
        let mid_blur = image::imageops::blur(&mid, 1.5);
        image::imageops::resize(&mid_blur, img_w, sample_h, FilterType::Triangle)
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
            let orig = rgba.get_pixel(x, gy).0;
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

    // Width fit only — never shrink below ~90% of the panel-derived size
    let fit = |font: &ab_glyph::FontVec, text: &str, scale: &mut PxScale, max_w: f32, px: &mut f32| {
        if text.is_empty() {
            return;
        }
        let floor = (*px * 0.90).max(16.0);
        while *px > floor && scaled_glyphs_total_width(font, text, *scale) > max_w {
            *px *= 0.95;
            *scale = scale_for_visual_height(font, *px);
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

    let start_x = match alignment {
        TextAlignment::Left => box_x as f32,
        TextAlignment::Center => box_x as f32 + ((box_w as f32 - text_w) * 0.5).max(0.0),
        TextAlignment::Right => (box_x as f32 + box_w as f32 - text_w).max(box_x as f32),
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
        match alignment {
            TextAlignment::Left => box_x as f32,
            TextAlignment::Center => box_x as f32 + ((box_w as f32 - tw) * 0.5).max(0.0),
            TextAlignment::Right => (box_x as f32 + box_w as f32 - tw).max(box_x as f32),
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

/// Render text in a specific zone with specified alignment
fn render_zone_text(
    img: &mut DynamicImage,
    font: &ab_glyph::FontVec,
    text: &str,
    scale: PxScale,
    panel_x: u32,
    panel_y: u32,
    panel_w: u32,
    panel_h: u32,
    zone_start: f32,
    zone_end: f32,
    text_color: &Rgba<u8>,
    alignment: TextAlignment,
) {
    use image::{GenericImageView, GenericImage};
    let (img_w, img_h) = img.dimensions();

    let scaled = font.as_scaled(scale);
    let text_width = scaled_glyphs_total_width(font, text, scale);

    // Calculate zone boundaries
    let zone_left = panel_x + (panel_w as f32 * zone_start) as u32;
    let zone_right = panel_x + (panel_w as f32 * zone_end) as u32;
    let zone_width = zone_right - zone_left;

    // Calculate X position based on alignment
    let start_x = match alignment {
        TextAlignment::Left => zone_left,
        TextAlignment::Center => {
            if text_width < zone_width as f32 {
                zone_left + ((zone_width as f32 - text_width) / 2.0).max(0.0) as u32
            } else {
                zone_left
            }
        }
        TextAlignment::Right => {
            if text_width < zone_width as f32 {
                (zone_right - text_width as u32).max(zone_left)
            } else {
                zone_right - text_width as u32
            }
        }
    };

    // Vertical centering (single line)
    let text_height = scaled.height().abs() + scaled.line_gap();
    let start_y = panel_y + ((panel_h as f32 - text_height) / 2.0).max(0.0) as u32;

    // Render text
    let mut cursor_x = start_x as f32;
    for c in text.chars() {
        let gid = scaled.glyph_id(c);
        let advance = scaled.h_advance(gid);
        let glyph = gid.with_scale_and_position(scale, point(cursor_x, start_y as f32));
        cursor_x += advance;

        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|lx, ly, alpha| {
                let gx = lx as f32 + bounds.min.x;
                let gy = ly as f32 + bounds.min.y;
                if gx >= 0.0 && gy >= 0.0 && gx < img_w as f32 && gy < img_h as f32 {
                    let px = gx as u32;
                    let py = gy as u32;
                    let fg_alpha = (alpha.min(1.0) * 255.0) as u8;
                    let existing = buf_get(img, px, py);
                    let blended = blend_pixels(text_color, fg_alpha, &existing);
                    buf_put(img, px, py, blended);
                }
            });
        }
    }
}

/// Render two-line text (parameters + date) in right zone
fn render_two_line_text(
    img: &mut DynamicImage,
    font: &ab_glyph::FontVec,
    line1: &str,
    line2: &str,
    scale: PxScale,
    panel_x: u32,
    panel_y: u32,
    panel_w: u32,
    panel_h: u32,
) {
    use image::{GenericImageView, GenericImage};
    let (_img_w, _img_h) = img.dimensions();

    let scaled = font.as_scaled(scale);

    // Right third of panel
    let zone_left = panel_x + (panel_w as f32 * 0.66) as u32;
    let zone_right = panel_x + panel_w;
    let zone_width = zone_right - zone_left;

    // Center horizontally in zone
    let text_width1 = scaled_glyphs_total_width(font, line1, scale);
    let start_x = zone_left + ((zone_width as f32 - text_width1) / 2.0).max(0.0) as u32;

    // Vertical position: line 1 at top, line 2 at bottom
    let _text_height = scaled.height().abs() + scaled.line_gap();
    let line1_y = panel_y + (panel_h as f32 * 0.25) as u32;
    let line2_y = panel_y + (panel_h as f32 * 0.55) as u32;

    // Render line 1
    render_text_at(img, font, line1, scale, start_x, line1_y);

    // Render line 2
    render_text_at(img, font, line2, scale, start_x, line2_y);
}

/// Render single line of text at position
fn render_text_at(
    img: &mut DynamicImage,
    font: &ab_glyph::FontVec,
    text: &str,
    scale: PxScale,
    start_x: u32,
    start_y: u32,
) {
    use image::{GenericImageView, GenericImage};
    let (img_w, img_h) = img.dimensions();
    let text_color = Rgba([255, 255, 255, 255]);

    let scaled = font.as_scaled(scale);
    let mut cursor_x = start_x as f32;

    for c in text.chars() {
        let gid = scaled.glyph_id(c);
        let advance = scaled.h_advance(gid);
        let glyph = gid.with_scale_and_position(scale, point(cursor_x, start_y as f32));
        cursor_x += advance;

        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|lx, ly, alpha| {
                let gx = lx as f32 + bounds.min.x;
                let gy = ly as f32 + bounds.min.y;
                if gx >= 0.0 && gy >= 0.0 && gx < img_w as f32 && gy < img_h as f32 {
                    let px = gx as u32;
                    let py = gy as u32;
                    let fg_alpha = (alpha.min(1.0) * 255.0) as u8;
                    let existing = buf_get(img, px, py);
                    let blended = blend_pixels(&text_color, fg_alpha, &existing);
                    buf_put(img, px, py, blended);
                }
            });
        }
    }
}

/// Render watermark text onto the image border
fn render_watermark_text(
    img: &mut DynamicImage,
    font_path: &Path,
    font_size: u32,
    exif: &ExifData,
    borders: &BorderSizes,
    text_color: &Rgba<u8>,
) -> AppResult<()> {
    let text = exif.format_watermark();
    if text.is_empty() {
        return Ok(());
    }

    let font_bytes = font::load_font_bytes(font_path)?;
    let font = ab_glyph::FontVec::try_from_vec(font_bytes)
        .map_err(|e| AppError::FontError(e.to_string()))?;

    use image::{GenericImageView, GenericImage};
    let (img_w, img_h) = img.dimensions();

    let scale = PxScale::from(font_size as f32);
    let scaled = font.as_scaled(scale);

    // Measure total text width
    let text_width = scaled_glyphs_total_width(&font, &text, scale);
    if text_width == 0.0 {
        return Ok(());
    }

    // Center text horizontally in the border area
    let start_x = ((img_w as f32 - text_width) / 2.0).max(0.0);

    // --- Two-pass approach for vertical centering ---
    // Pass 1: render glyphs at y=0 to measure actual pixel bounds
    let mut min_py = f32::INFINITY;
    let mut max_py = f32::NEG_INFINITY;
    let mut cursor_x = start_x;

    for c in text.chars() {
        let gid = scaled.glyph_id(c);
        let advance = scaled.h_advance(gid);
        let glyph = gid.with_scale_and_position(scale, point(cursor_x, 0.0));
        cursor_x += advance;

        if let Some(outlined) = font.outline_glyph(glyph) {
            let b = outlined.px_bounds();
            min_py = min_py.min(b.min.y);
            max_py = max_py.max(b.max.y);
        }
    }

    let text_pixel_height = (max_py - min_py).max(1.0);
    let border_top = img_h - borders.bottom;
    let border_top_f = border_top as f32;

    // Pass 2: position glyphs so their pixel bounds are centered in the border
    let target_min_y = border_top_f + (borders.bottom as f32 - text_pixel_height) / 2.0;
    let y_offset = target_min_y - min_py;

    cursor_x = start_x;
    for c in text.chars() {
        let gid = scaled.glyph_id(c);
        let advance = scaled.h_advance(gid);
        let mut glyph = gid.with_scale_and_position(scale, point(cursor_x, 0.0));
        glyph.position.y += y_offset;
        cursor_x += advance;

        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|lx, ly, alpha| {
                // Convert rasterizer-local coords to global image coords
                let gx = lx as f32 + bounds.min.x;
                let gy = ly as f32 + bounds.min.y;
                if gx >= 0.0
                    && gy >= 0.0
                    && gx < img_w as f32
                    && gy < img_h as f32
                    && gy >= border_top as f32
                {
                    let px = gx as u32;
                    let py = gy as u32;
                    let fg_alpha = (alpha.min(1.0) * 255.0) as u8;
                    let existing = buf_get(img, px, py);
                    let blended = blend_pixels(text_color, fg_alpha, &existing);
                    buf_put(img, px, py, blended);
                }
            });
        }
    }

    Ok(())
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
            use std::io::Write;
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
