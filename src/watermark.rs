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
    pub font_size: u32,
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
        let font_path = font::resolve_font_path(args.font.as_deref())?;
        let bg_color = Self::parse_hex_color(&args.color)?;
        let text_color = Self::parse_hex_color(&args.text_color)?;

        let border_bottom = args.border_height;
        let border_top = args.border_top;
        let border_side = args.border_side.unwrap_or((border_bottom as f32 * 0.08).round().max(10.0) as u32);

        Ok(WatermarkOpts {
            border_bottom,
            border_top,
            border_left: border_side,
            border_right: border_side,
            font_path,
            font_size: args.font_size,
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

    // 4. Apply frosted glass borders
    let mut watermarked = apply_frosted_borders(&img, &borders, opts.blur_radius)?;

    // 5. Render watermark text
    render_watermark_text(
        &mut watermarked,
        &opts.font_path,
        effective_font_size,
        &exif,
        &borders,
        &opts.text_color,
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
    let w = raw.width;
    let h = raw.height;
    let mut out = vec![0u8; w * h * 3];

    // Get raw data as f32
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
            let r = sample_channel(&data, w, h, x, y, 0);
            let g = sample_channel(&data, w, h, x, y, 1);
            let b = sample_channel(&data, w, h, x, y, 2);
            let pi = idx * 3;
            out[pi] = r;
            out[pi + 1] = g;
            out[pi + 2] = b;
        }
    }

    out
}

/// Sample a single channel from Bayer data (simplified)
fn sample_channel(data: &[f32], _w: usize, _h: usize, x: usize, y: usize, _channel: usize) -> u8 {
    // Simplified: just take the value at this position (not a real demosaic)
    let idx = y * _w + x;
    if idx < data.len() {
        clamp_f32(data[idx])
    } else {
        0
    }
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
    if text.is_empty() {
        return Ok((opts.font_size, BorderSizes {
            top: opts.border_top.unwrap_or(0),
            bottom: opts.border_bottom,
            left: opts.border_left,
            right: opts.border_right,
        }));
    }

    let font_bytes = font::load_font_bytes(&opts.font_path)?;
    let font = ab_glyph::FontVec::try_from_vec(font_bytes)
        .map_err(|e| AppError::FontError(e.to_string()))?;

    // Auto-scale font size based on image width
    let effective_font_size = if opts.font_size <= 16 {
        let auto_size = (img_w as f32 / 50.0).round() as u32;
        auto_size.clamp(20, 150)
    } else {
        opts.font_size
    };

    let scale = PxScale::from(effective_font_size as f32);
    let scaled = font.as_scaled(scale);
    let text_height = scaled.height().abs() + scaled.line_gap();
    // Use 2.0x multiplier for comfortable padding above/below text
    let bottom = opts.border_bottom.max((text_height * 2.0).ceil() as u32);
    let top = opts.border_top.unwrap_or((bottom as f32 * 0.15).round() as u32);
    let side = opts.border_left.max((bottom as f32 * 0.08).round().max(10.0) as u32);

    Ok((effective_font_size, BorderSizes { top, bottom, left: side, right: side }))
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

    use image::GenericImageView;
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
        "jpg" | "jpeg" => img
            .clone()
            .save_with_format(path, image::ImageFormat::Jpeg)
            .map_err(|e| AppError::ImageError(e)),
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
