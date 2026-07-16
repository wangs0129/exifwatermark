use std::path::Path;

use little_exif::exif_tag::ExifTag;
use little_exif::metadata::Metadata;
use little_exif::exif_tag_format::RATIONAL64U;
use little_exif::rational::uR64;
use serde::Serialize;

use crate::error::{AppError, AppResult};

/// Represents parsed EXIF data from a photo
#[derive(Debug, Clone, Default, Serialize)]
pub struct ExifData {
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens_model: Option<String>,
    pub f_number: Option<String>,
    pub focal_length: Option<String>,
    pub exposure_time: Option<String>,
    pub iso_speed: Option<String>,
    pub date_time_original: Option<String>,
}

impl ExifData {
    /// Format all EXIF fields into a single watermark string
    pub fn format_watermark(&self) -> String {
        let mut parts: Vec<String> = Vec::new();

        let camera = match (&self.make, &self.model) {
            (Some(make), Some(model)) => format!("{} {}", make, model),
            (Some(make), None) => make.clone(),
            (None, Some(model)) => model.clone(),
            _ => String::new(),
        };
        if !camera.is_empty() {
            parts.push(camera);
        }

        if let Some(lens) = &self.lens_model {
            parts.push(lens.clone());
        }
        if let Some(aperture) = &self.f_number {
            parts.push(format!("f/{}", aperture));
        }
        if let Some(fl) = &self.focal_length {
            let num_part = fl.split(' ').next().unwrap_or(fl);
            parts.push(format!("{}mm", num_part));
        }
        if let Some(shutter) = &self.exposure_time {
            parts.push(format_shutter_speed(shutter));
        }
        if let Some(iso) = &self.iso_speed {
            parts.push(format!("ISO {}", iso));
        }
        if let Some(date) = &self.date_time_original {
            parts.push(format_date(date));
        }

        parts.join(" | ")
    }
}

pub fn format_shutter_speed_display(speed: &str) -> String {
    format_shutter_speed(speed)
}

fn format_shutter_speed(speed: &str) -> String {
    if let Ok(val) = speed.parse::<f64>() {
        if val > 0.0 && val < 1.0 {
            let denominator = (1.0 / val).round() as u32;
            if denominator > 0 { return format!("1/{}s", denominator); }
        }
        return format!("{:.1}s", val);
    }
    speed.to_string()
}

fn format_date(date: &str) -> String {
    if date.len() >= 19 { date.to_string() } else { date.to_string() }
}

/// Read EXIF data from an image file using little_exif (pure Rust)
pub fn read_exif(path: &Path) -> AppResult<ExifData> {
    let metadata = match Metadata::new_from_path(path) {
        Ok(m) => m,
        Err(_) => return Ok(ExifData::default()),
    };

    let mut result = ExifData::default();

    // String tags
    macro_rules! get_str {
        ($tag:expr) => {
            metadata.get_tag(&$tag).next().and_then(|t| {
                if let ExifTag::Make(s) = t { Some(s.clone()) }
                else if let ExifTag::Model(s) = t { Some(s.clone()) }
                else if let ExifTag::LensModel(s) = t { Some(s.clone()) }
                else if let ExifTag::DateTimeOriginal(s) = t { Some(s.clone()) }
                else { None }
            })
        };
    }

    result.make = get_str!(ExifTag::Make(String::new()));
    result.model = get_str!(ExifTag::Model(String::new()));
    result.lens_model = get_str!(ExifTag::LensModel(String::new()));
    result.date_time_original = get_str!(ExifTag::DateTimeOriginal(String::new()));

    // Rational tags — always format as simplified fraction string
    macro_rules! get_rat {
        ($tag:expr) => {
            metadata.get_tag(&$tag).next().and_then(|t| {
                if let ExifTag::FNumber(ref rats) = t { format_rational_vec(rats) }
                else if let ExifTag::FocalLength(ref rats) = t { format_rational_vec(rats) }
                else if let ExifTag::ExposureTime(ref rats) = t { format_rational_vec(rats) }
                else { None }
            })
        };
    }

    result.f_number = get_rat!(ExifTag::FNumber(vec![])).map(|s| {
        // FNumber: "28/5" → "5.6" for display
        if let Some(pos) = s.find('/') {
            if let (Ok(num), Ok(den)) = (s[..pos].parse::<f64>(), s[pos+1..].parse::<f64>()) {
                if den != 0.0 { return format!("{:.1}", num / den); }
            }
        }
        s
    });

    result.focal_length = get_rat!(ExifTag::FocalLength(vec![])).map(|s| {
        // FocalLength: "4000/10" → "400" for display
        if let Some(pos) = s.find('/') {
            if let (Ok(num), Ok(den)) = (s[..pos].parse::<f64>(), s[pos+1..].parse::<f64>()) {
                if den != 0.0 { return format!("{:.0}", num / den); }
            }
        }
        s
    });

    result.exposure_time = get_rat!(ExifTag::ExposureTime(vec![])).map(|s| {
        // ExposureTime: "10/4000" → "1/400" for display
        if let Some(pos) = s.find('/') {
            if let (Ok(num), Ok(den)) = (s[..pos].parse::<f64>(), s[pos+1..].parse::<f64>()) {
                if den != 0.0 {
                    let val = num / den;
                    if val > 0.0 && val < 1.0 {
                        let d = (1.0 / val).round() as u32;
                        if d > 0 { return format!("1/{}", d); }
                    }
                    return format!("{:.1}", val);
                }
            }
        }
        s
    });

    // ISO Speed: try multiple tag names (cameras use different ones)
    macro_rules! get_iso {
        ($tag:expr) => {
            metadata.get_tag(&$tag).next().and_then(|t| {
                if let ExifTag::ISOSpeed(ref vals) = t {
                    if !vals.is_empty() { Some(vals[0].to_string()) } else { None }
                } else if let ExifTag::ISO(ref vals) = t {
                    if !vals.is_empty() { Some(vals[0].to_string()) } else { None }
                } else { None }
            })
        };
    }

    result.iso_speed = get_iso!(ExifTag::ISOSpeed(vec![]))
        .or_else(|| get_iso!(ExifTag::ISO(vec![])));

    Ok(result)
}

fn format_rational_vec(rats: &RATIONAL64U) -> Option<String> {
    if rats.is_empty() { return None; }
    let r = &rats[0];
    if r.denominator == 1 {
        return Some(r.nominator.to_string());
    }
    Some(format!("{}/{}", r.nominator, r.denominator))
}

/// Write EXIF data to an image file using little_exif (pure Rust)
pub fn write_exif(path: &Path, exif: &ExifData) -> AppResult<()> {
    let mut metadata = match Metadata::new_from_path(path) {
        Ok(m) => m,
        Err(_) => Metadata::new(),
    };

    if let Some(ref make) = exif.make {
        metadata.set_tag(ExifTag::Make(make.clone()));
    }
    if let Some(ref model) = exif.model {
        metadata.set_tag(ExifTag::Model(model.clone()));
    }
    if let Some(ref lens) = exif.lens_model {
        metadata.set_tag(ExifTag::LensModel(lens.clone()));
    }
    if let Some(ref aperture) = exif.f_number {
        if let Some(r) = parse_rational(aperture) {
            metadata.set_tag(ExifTag::FNumber(vec![r]));
        }
    }
    if let Some(ref fl) = exif.focal_length {
        if let Some(r) = parse_rational(fl.split(' ').next().unwrap_or(fl)) {
            metadata.set_tag(ExifTag::FocalLength(vec![r]));
        }
    }
    if let Some(ref shutter) = exif.exposure_time {
        if let Some(r) = parse_rational(shutter) {
            metadata.set_tag(ExifTag::ExposureTime(vec![r]));
        }
    }
    if let Some(ref iso) = exif.iso_speed {
        if let Ok(val) = iso.parse::<u32>() {
            metadata.set_tag(ExifTag::ISOSpeed(vec![val]));
        }
    }
    if let Some(ref date) = exif.date_time_original {
        metadata.set_tag(ExifTag::DateTimeOriginal(date.clone()));
    }

    metadata.write_to_file(path)
        .map_err(|e| AppError::ExiftoolError(format!("Failed to write EXIF: {}", e)))?;

    Ok(())
}

fn parse_rational(s: &str) -> Option<uR64> {
    if s.contains('/') {
        let parts: Vec<&str> = s.split('/').collect();
        if parts.len() == 2 {
            if let (Ok(num), Ok(den)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                return Some(uR64 { nominator: num, denominator: den });
            }
        }
    }
    // Handle decimal values like "5.6" → convert to rational approximation
    if let Ok(val) = s.parse::<f64>() {
        if val > 0.0 {
            // Approximate decimal as fraction
            let scaled = val * 10.0;
            let num = scaled.round() as u32;
            let den = 10u32;
            // Simplify by dividing by GCD
            let gcd = gcd(num, den);
            return Some(uR64 {
                nominator: num / gcd,
                denominator: den / gcd,
            });
        }
    }
    if let Ok(val) = s.parse::<u32>() {
        return Some(uR64 { nominator: val, denominator: 1 });
    }
    None
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a
}

/// Remove watermark-related EXIF tags from an image
pub fn remove_exif_tags(path: &Path) -> AppResult<()> {
    let mut metadata = match Metadata::new_from_path(path) {
        Ok(m) => m,
        Err(_) => Metadata::new(),
    };

    let tags = [
        ExifTag::Make(String::new()),
        ExifTag::Model(String::new()),
        ExifTag::LensModel(String::new()),
        ExifTag::FNumber(vec![]),
        ExifTag::FocalLength(vec![]),
        ExifTag::ExposureTime(vec![]),
        ExifTag::ISOSpeed(vec![]),
        ExifTag::DateTimeOriginal(String::new()),
    ];

    for tag in &tags {
        metadata.remove_tag(tag.clone());
    }

    metadata.write_to_file(path)
        .map_err(|e| AppError::ExiftoolError(format!("Failed to write EXIF: {}", e)))?;

    Ok(())
}

#[allow(dead_code)]
pub fn show_exif(path: &Path) -> AppResult<ExifData> {
    read_exif(path)
}
