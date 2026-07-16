use std::path::Path;

use ab_glyph::{point, Font, Glyph, PxScale, ScaleFont};
use image::{DynamicImage, ImageBuffer, Rgba};

use crate::cli::AddArgs;
use crate::error::{AppError, AppResult};
use crate::exif::ExifData;
use crate::font;

/// Watermark options extracted from CLI args
pub struct WatermarkOpts {
    pub border_height: u32,
    pub font_path: std::path::PathBuf,
    pub font_size: u32,
    #[allow(dead_code)]
    pub bg_color: Rgba<u8>,
    pub text_color: Rgba<u8>,
    #[allow(dead_code)]
    pub opacity: f32,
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

        Ok(WatermarkOpts {
            border_height: args.border_height,
            font_path,
            font_size: args.font_size,
            bg_color,
            text_color,
            opacity: args.opacity,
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

    // 3. Compute effective font size and border height
    let (effective_font_size, effective_border_height) = compute_effective_sizes(&img, &opts, &exif)?;

    // 4. Extend image bottom with border
    let mut watermarked = extend_bottom(&img, effective_border_height)?;

    // 5. Render watermark text
    render_watermark_text(&mut watermarked, &opts.font_path, effective_font_size, &exif, effective_border_height, &opts.text_color)?;

    // 6. Save the output image
    save_image(&watermarked, output)?;

    // 7. Write EXIF data if requested
    if args.exif {
        crate::exif::write_exif(output, &exif)?;
    }

    Ok(())
}

/// Load an image from file, handling NEF/RAW via ImageMagick
fn load_image(path: &Path) -> AppResult<DynamicImage> {
    let ext = path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    // Handle RAW formats via ImageMagick
    if is_raw_format(&ext) {
        return load_via_imagemagick(path);
    }

    // Load directly
    image::open(path)
        .map_err(|e| AppError::ImageError(e))
}

/// Check if extension is a RAW format
fn is_raw_format(ext: &str) -> bool {
    let ext_lower = ext.to_lowercase();
    matches!(ext_lower.as_str(), "nef" | "cr2" | "cr3" | "raf" | "orf" | "sr2" | "dng" | "arw" | "raw")
}

/// Load a RAW image via ImageMagick conversion to PNG
fn load_via_imagemagick(path: &Path) -> AppResult<DynamicImage> {
    let temp_dir = std::env::temp_dir();
    let temp_path = temp_dir.join(format!(
        "exifwatermark_{}.png",
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
    ));

    // Convert RAW to PNG using ImageMagick
    let status = std::process::Command::new("magick")
        .args([path, &temp_path])
        .status()
        .map_err(|e| AppError::IoError(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("ImageMagick 'magick' command not found: {}. Please install imagemagick.", e),
        )))?;

    if !status.success() {
        return Err(AppError::IoError(std::io::Error::new(
            std::io::ErrorKind::Other,
            "ImageMagick conversion failed",
        )));
    }

    // Load the converted PNG
    let img = image::open(&temp_path)?;

    // Clean up temp file
    let _ = std::fs::remove_file(&temp_path);

    Ok(img)
}

/// Extend image bottom by adding a border of given height
fn extend_bottom(img: &DynamicImage, height: u32) -> AppResult<DynamicImage> {
    use image::{GenericImageView, GenericImage};

    let (w, h) = img.dimensions();
    let new_h = h + height;

    let mut extended = ImageBuffer::new(w, new_h);
    let _ = extended.copy_from(&img.to_rgba8(), 0, 0);

    Ok(DynamicImage::ImageRgba8(extended))
}

/// Compute effective font size and border height based on image dimensions
fn compute_effective_sizes(img: &DynamicImage, opts: &WatermarkOpts, exif: &ExifData) -> AppResult<(u32, u32)> {
    use image::GenericImageView;
    let (img_w, _) = img.dimensions();

    let text = exif.format_watermark();
    if text.is_empty() {
        return Ok((opts.font_size, opts.border_height));
    }

    let font_bytes = font::load_font_bytes(&opts.font_path)?;
    let font = ab_glyph::FontVec::try_from_vec(font_bytes)
        .map_err(|e| AppError::FontError(e.to_string()))?;

    // Auto-scale font size based on image width
    let effective_font_size = if opts.font_size <= 16 {
        let auto_size = (img_w as f32 / 80.0).round() as u32;
        auto_size.clamp(16, 120)
    } else {
        opts.font_size
    };

    let scale = PxScale::from(effective_font_size as f32);
    let scaled = font.as_scaled(scale);
    let text_height = scaled.height().abs() + scaled.line_gap();
    let effective_border_height = opts.border_height.max((text_height * 1.6).ceil() as u32);

    Ok((effective_font_size, effective_border_height))
}

/// Render watermark text onto the image border
fn render_watermark_text(
    img: &mut DynamicImage,
    font_path: &Path,
    font_size: u32,
    exif: &ExifData,
    border_height: u32,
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
    // Center text vertically in the border area
    let ascent = scaled.ascent();
    let descent = scaled.descent(); // negative value
    let text_total_height = ascent - descent; // positive
    let border_top = img_h - border_height;
    let border_top_f = border_top as f32;
    // Baseline position: shift text so it's centered in the border
    // text occupies [baseline + descent, baseline + ascent]
    // We want: baseline + descent = border_top + (border_height - text_total_height) / 2
    let start_y = border_top_f + (border_height as f32 - text_total_height) / 2.0 - descent;

    draw_text(img, &font, &text, start_x, start_y, scale, text_color, img_w, img_h, border_height)?;

    Ok(())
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

/// Draw text onto the image buffer using ab_glyph outlined glyphs
fn draw_text(
    img: &mut DynamicImage,
    font: &ab_glyph::FontVec,
    text: &str,
    start_x: f32,
    start_y: f32,
    scale: PxScale,
    color: &Rgba<u8>,
    img_w: u32,
    img_h: u32,
    border_height: u32,
) -> AppResult<()> {
    let mut buf = match img {
        DynamicImage::ImageRgba8(b) => b.clone(),
        _ => img.to_rgba8(),
    };

    let border_top = img_h - border_height;

    // Position all glyphs
    let mut glyphs: Vec<Glyph> = Vec::new();
    let mut cursor_x = start_x;

    let scaled = font.as_scaled(scale);
    for c in text.chars() {
        let gid = scaled.glyph_id(c);
        let advance = scaled.h_advance(gid);
        let glyph = gid.with_scale_and_position(scale, point(cursor_x, start_y));
        glyphs.push(glyph);
        cursor_x += advance;
    }

    // Outline and draw each glyph
    for glyph in &glyphs {
        if let Some(outlined) = font.outline_glyph(glyph.clone()) {
            let bounds = outlined.px_bounds();
            let off_x = bounds.min.x;
            let off_y = bounds.min.y;
            outlined.draw(|lx, ly, alpha| {
                // Convert local rasterizer coordinates to global image coordinates
                let gx = lx as f32 + off_x;
                let gy = ly as f32 + off_y;
                if gx >= 0.0 && gy >= 0.0 && gx < img_w as f32 && gy < img_h as f32 {
                    let px = gx as u32;
                    let py = gy as u32;
                    if py >= border_top {
                        let fg_alpha = (alpha.min(1.0) * 255.0) as u8;
                        let existing = buf.get_pixel(px, py);
                        let blended = blend_pixels(color, fg_alpha, existing);
                        buf.put_pixel(px, py, blended);
                    }
                }
            });
        }
    }

    *img = DynamicImage::ImageRgba8(buf);
    Ok(())
}

/// Blend a foreground pixel with alpha over a background pixel
fn blend_pixels(fg: &Rgba<u8>, fg_alpha: u8, bg: &Rgba<u8>) -> Rgba<u8> {
    let fg_a = fg_alpha as f32 / 255.0;
    let bg_a = bg[3] as f32 / 255.0;

    let out_a = fg_a + bg_a * (1.0 - fg_a);
    let mut out = [0u8; 4];

    for c in 0..3 {
        out[c] = ((fg[c] as f32 * fg_a + bg[c] as f32 * bg_a * (1.0 - fg_a)) / out_a.max(0.001)) as u8;
    }
    out[3] = (out_a * 255.0) as u8;

    Rgba(out)
}

/// Save image in the appropriate format
fn save_image(img: &DynamicImage, path: &Path) -> AppResult<()> {
    let ext = path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("jpg")
        .to_lowercase();

    match ext.as_str() {
        "jpg" | "jpeg" => {
            img.clone()
                .save_with_format(path, image::ImageFormat::Jpeg)
                .map_err(|e| AppError::ImageError(e))?;
        }
        "png" => {
            img.clone()
                .save(path)
                .map_err(|e| AppError::ImageError(e))?;
        }
        "webp" => {
            img.clone()
                .save_with_format(path, image::ImageFormat::WebP)
                .map_err(|e| AppError::ImageError(e))?;
        }
        "gif" => {
            img.clone()
                .save(path)
                .map_err(|e| AppError::ImageError(e))?;
        }
        "bmp" => {
            img.clone()
                .save(path)
                .map_err(|e| AppError::ImageError(e))?;
        }
        "tiff" | "tif" => {
            img.clone()
                .save(path)
                .map_err(|e| AppError::ImageError(e))?;
        }
        _ => {
            img.clone()
                .save(path)
                .map_err(|e| AppError::ImageError(e))?;
        }
    }

    Ok(())
}
