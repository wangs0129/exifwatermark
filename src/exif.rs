use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// Represents parsed EXIF data from a photo
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ExifData {
    #[serde(default)]
    pub make: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub lens_model: Option<String>,
    #[serde(default)]
    pub f_number: Option<String>,
    #[serde(default)]
    pub focal_length: Option<String>,
    #[serde(default)]
    pub exposure_time: Option<String>,
    #[serde(default)]
    pub iso_speed: Option<String>,
    #[serde(default)]
    pub date_time_original: Option<String>,
}

impl ExifData {
    /// Format all EXIF fields into a single watermark string
    pub fn format_watermark(&self) -> String {
        let mut parts: Vec<String> = Vec::new();

        // Camera info
        let camera = match (&self.make, &self.model) {
            (Some(make), Some(model)) => format!("{} {}", make, model),
            (Some(make), None) => make.clone(),
            (None, Some(model)) => model.clone(),
            _ => String::new(),
        };
        if !camera.is_empty() {
            parts.push(camera);
        }

        // Lens
        if let Some(lens) = &self.lens_model {
            parts.push(lens.clone());
        }

        // Aperture
        if let Some(aperture) = &self.f_number {
            parts.push(format!("f/{}", aperture));
        }

        // Focal length
        if let Some(fl) = &self.focal_length {
            let num_part = fl.split(' ').next().unwrap_or(fl);
            parts.push(format!("{}mm", num_part));
        }

        // Shutter speed
        if let Some(shutter) = &self.exposure_time {
            parts.push(format_shutter_speed(shutter));
        }

        // ISO
        if let Some(iso) = &self.iso_speed {
            parts.push(format!("ISO {}", iso));
        }

        // Date
        if let Some(date) = &self.date_time_original {
            parts.push(format_date(date));
        }

        parts.join(" | ")
    }
}

/// Public wrapper for display formatting (used by main.rs)
pub fn format_shutter_speed_display(speed: &str) -> String {
    format_shutter_speed(speed)
}

/// Parse shutter speed string to display format
fn format_shutter_speed(speed: &str) -> String {
    // Try to convert decimal shutter speed to fraction
    if let Ok(val) = speed.parse::<f64>() {
        if val > 0.0 && val < 1.0 {
            let denominator = (1.0 / val).round() as u32;
            if denominator > 0 {
                return format!("1/{}s", denominator);
            }
        }
        return format!("{:.1}s", val);
    }

    // Already in fraction format like "1/250" — return as-is
    speed.to_string()
}

/// Format date string to consistent format
fn format_date(date: &str) -> String {
    if date.len() >= 19 {
        return date.to_string();
    }
    date.to_string()
}

/// Helper: extract a string value from a serde_json::Value that might be a number or string
fn value_to_string(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Read EXIF data from an image file using exiftool
pub fn read_exif(path: &Path) -> AppResult<ExifData> {
    let output = Command::new("exiftool")
        .args(["-json", "-all"])
        .arg(path)
        .output()
        .map_err(|e| AppError::ExiftoolError(format!("Failed to run exiftool: {}", e)))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::ExiftoolError(format!(
            "exiftool failed: {}",
            stderr.trim()
        )));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let exif_data: Vec<ExifEntry> = serde_json::from_str(&stdout)
        .map_err(|e| AppError::ExiftoolError(format!("Failed to parse exiftool JSON: {}", e)))?;

    if exif_data.is_empty() {
        return Ok(ExifData::default());
    }

    let entry = &exif_data[0];
    Ok(ExifData {
        make: entry.get("Make"),
        model: entry.get("Model"),
        lens_model: entry.get("LensModel"),
        f_number: entry.get("FNumber").or_else(|| entry.get("ApertureValue")),
        focal_length: entry.get("FocalLength"),
        exposure_time: entry.get("ExposureTime"),
        iso_speed: entry.get("ISOSpeedRatings").or_else(|| entry.get("ISO")),
        date_time_original: entry.get("DateTimeOriginal"),
    })
}

#[derive(Deserialize, Debug)]
struct ExifEntry(serde_json::Value);

impl ExifEntry {
    fn get(&self, key: &str) -> Option<String> {
        // The JSON output is an array of objects. Each object may have the key directly,
        // or nested under groups like "EXIF", "GPS", etc.
        // First check top-level
        if let Some(obj) = self.0.as_object() {
            if let Some(v) = obj.get(key) {
                return value_to_string(v);
            }
        }

        // Then check nested EXIF group
        if let Some(obj) = self.0.as_object() {
            if let Some(exif_obj) = obj.get("EXIF").and_then(|v| v.as_object()) {
                if let Some(v) = exif_obj.get(key) {
                    return value_to_string(v);
                }
            }
        }

        // Check nested Image group
        if let Some(obj) = self.0.as_object() {
            if let Some(img_obj) = obj.get("Image").and_then(|v| v.as_object()) {
                if let Some(v) = img_obj.get(key) {
                    return value_to_string(v);
                }
            }
        }

        None
    }
}

/// Write EXIF data to an image file using exiftool
pub fn write_exif(path: &Path, exif: &ExifData) -> AppResult<()> {
    let mut cmd = Command::new("exiftool");
    cmd.arg("-overwrite_original");

    macro_rules! add_tag {
        ($cmd:expr, $field:expr, $tag:expr) => {
            if let Some(ref val) = $field {
                $cmd.arg(format!("{}={}", $tag, val));
            }
        };
    }

    add_tag!(cmd, exif.make, "-Make");
    add_tag!(cmd, exif.model, "-Model");
    add_tag!(cmd, exif.lens_model, "-LensModel");
    add_tag!(cmd, exif.f_number, "-FNumber");
    add_tag!(cmd, exif.focal_length, "-FocalLength");
    add_tag!(cmd, exif.exposure_time, "-ExposureTime");
    add_tag!(cmd, exif.iso_speed, "-ISOSpeedRatings");
    add_tag!(cmd, exif.date_time_original, "-DateTimeOriginal");

    cmd.arg(path);

    let output = cmd.output()
        .map_err(|e| AppError::ExiftoolError(format!("Failed to run exiftool: {}", e)))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::ExiftoolError(format!(
            "exiftool write failed: {}",
            stderr.trim()
        )));
    }

    Ok(())
}

/// Remove watermark-related EXIF tags from an image
pub fn remove_exif_tags(path: &Path) -> AppResult<()> {
    let tags = [
        "Make", "Model", "LensModel", "FNumber",
        "FocalLength", "ExposureTime", "ISOSpeedRatings",
        "DateTimeOriginal",
    ];

    let mut cmd = Command::new("exiftool");
    cmd.arg("-overwrite_original");

    for tag in &tags {
        cmd.arg(format!("-{}=", tag));
    }

    cmd.arg(path);

    let output = cmd.output()
        .map_err(|e| AppError::ExiftoolError(format!("Failed to run exiftool: {}", e)))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::ExiftoolError(format!(
            "exiftool remove failed: {}",
            stderr.trim()
        )));
    }

    Ok(())
}

/// Show EXIF information for a file
#[allow(dead_code)]
pub fn show_exif(path: &Path) -> AppResult<ExifData> {
    read_exif(path)
}
