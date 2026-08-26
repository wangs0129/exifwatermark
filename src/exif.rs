use std::path::Path;

use little_exif::exif_tag::ExifTag;
use little_exif::metadata::Metadata;
use little_exif::exif_tag_format::RATIONAL64U;
use little_exif::rational::uR64;
use serde::Serialize;

use crate::error::{AppError, AppResult};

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
            parts.push(date.clone());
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
            if denominator > 0 {
                return format!("1/{}s", denominator);
            }
        }
        return format!("{:.1}s", val);
    }
    speed.to_string()
}

pub fn read_exif(path: &Path) -> AppResult<ExifData> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();

    if is_raw_format(&ext) {
        if let Some(exif) = read_exif_from_tiff(path)? {
            return Ok(exif);
        }
    }

    read_exif_little_exif(path)
}

fn is_raw_format(ext: &str) -> bool {
    matches!(ext.to_lowercase().as_str(), "nef" | "cr2" | "cr3" | "raf" | "orf" | "sr2" | "dng" | "arw" | "raw")
}

/// Parse EXIF from TIFF-based RAW files
fn read_exif_from_tiff(path: &Path) -> AppResult<Option<ExifData>> {
    let data = std::fs::read(path)?;

    if data.len() < 24 {
        return Ok(None);
    }

    let endian = if &data[0..2] == b"II" { "<" } else if &data[0..2] == b"MM" { ">" } else { return Ok(None); };

    let ifd0_ptr = if endian == "<" {
        u32::from_le_bytes([data[4], data[5], data[6], data[7]])
    } else {
        u32::from_be_bytes([data[4], data[5], data[6], data[7]])
    } as usize;

    let ifd0_pos = ifd0_ptr;
    if ifd0_pos + 2 > data.len() {
        return Ok(None);
    }

    let num_entries = if endian == "<" {
        u16::from_le_bytes([data[ifd0_pos], data[ifd0_pos + 1]]) as usize
    } else {
        u16::from_be_bytes([data[ifd0_pos], data[ifd0_pos + 1]]) as usize
    };

    // Find ExifIFD pointer (tag 0x8769)
    let mut exif_ifd_ptr = 0usize;
    for i in 0..num_entries {
        let entry_pos = ifd0_pos + 2 + i * 12;
        if entry_pos + 12 > data.len() { break; }

        let tag = if endian == "<" {
            u16::from_le_bytes([data[entry_pos], data[entry_pos + 1]])
        } else {
            u16::from_be_bytes([data[entry_pos], data[entry_pos + 1]])
        };

        if tag == 0x8769 {
            exif_ifd_ptr = if endian == "<" {
                u32::from_le_bytes([data[entry_pos + 8], data[entry_pos + 9], data[entry_pos + 10], data[entry_pos + 11]]) as usize
            } else {
                u32::from_be_bytes([data[entry_pos + 8], data[entry_pos + 9], data[entry_pos + 10], data[entry_pos + 11]]) as usize
            };
            break;
        }
    }

    if exif_ifd_ptr == 0 {
        return Ok(None);
    }

    let exif_ifd_pos = exif_ifd_ptr;
    if exif_ifd_pos + 2 > data.len() {
        return Ok(None);
    }

    let exif_num_entries = if endian == "<" {
        u16::from_le_bytes([data[exif_ifd_pos], data[exif_ifd_pos + 1]]) as usize
    } else {
        u16::from_be_bytes([data[exif_ifd_pos], data[exif_ifd_pos + 1]]) as usize
    };

    let mut result = ExifData::default();

    for i in 0..exif_num_entries {
        let entry_pos = exif_ifd_pos + 2 + i * 12;
        if entry_pos + 12 > data.len() { break; }

        let tag = if endian == "<" {
            u16::from_le_bytes([data[entry_pos], data[entry_pos + 1]])
        } else {
            u16::from_be_bytes([data[entry_pos], data[entry_pos + 1]])
        };

        let type_ = if endian == "<" {
            u16::from_le_bytes([data[entry_pos + 2], data[entry_pos + 3]])
        } else {
            u16::from_be_bytes([data[entry_pos + 2], data[entry_pos + 3]])
        };

        let count = if endian == "<" {
            u32::from_le_bytes([data[entry_pos + 4], data[entry_pos + 5], data[entry_pos + 6], data[entry_pos + 7]])
        } else {
            u32::from_be_bytes([data[entry_pos + 4], data[entry_pos + 5], data[entry_pos + 6], data[entry_pos + 7]])
        };

        let value = if endian == "<" {
            u32::from_le_bytes([data[entry_pos + 8], data[entry_pos + 9], data[entry_pos + 10], data[entry_pos + 11]])
        } else {
            u32::from_be_bytes([data[entry_pos + 8], data[entry_pos + 9], data[entry_pos + 10], data[entry_pos + 11]])
        };

        match tag {
            0x829a => { // ExposureTime
                if type_ == 5 && count >= 1 && (value as usize) + 8 <= data.len() {
                    let (num, den) = if endian == "<" {
                        (u32::from_le_bytes([data[value as usize], data[value as usize + 1], data[value as usize + 2], data[value as usize + 3]]),
                         u32::from_le_bytes([data[value as usize + 4], data[value as usize + 5], data[value as usize + 6], data[value as usize + 7]]))
                    } else {
                        (u32::from_be_bytes([data[value as usize], data[value as usize + 1], data[value as usize + 2], data[value as usize + 3]]),
                         u32::from_be_bytes([data[value as usize + 4], data[value as usize + 5], data[value as usize + 6], data[value as usize + 7]]))
                    };
                    if den > 0 {
                        let val = num as f64 / den as f64;
                        if val > 0.0 && val < 1.0 {
                            let d = (1.0 / val).round() as u32;
                            if d > 0 { result.exposure_time = Some(format!("1/{}", d)); }
                        }
                    }
                }
            }
            0x829d => { // FNumber
                if type_ == 5 && count >= 1 && (value as usize) + 8 <= data.len() {
                    let (num, den) = if endian == "<" {
                        (u32::from_le_bytes([data[value as usize], data[value as usize + 1], data[value as usize + 2], data[value as usize + 3]]),
                         u32::from_le_bytes([data[value as usize + 4], data[value as usize + 5], data[value as usize + 6], data[value as usize + 7]]))
                    } else {
                        (u32::from_be_bytes([data[value as usize], data[value as usize + 1], data[value as usize + 2], data[value as usize + 3]]),
                         u32::from_be_bytes([data[value as usize + 4], data[value as usize + 5], data[value as usize + 6], data[value as usize + 7]]))
                    };
                    if den > 0 {
                        result.f_number = Some(format!("{:.1}", num as f64 / den as f64));
                    }
                }
            }
            0x8827 => { // ISO - inline for count <= 4
                if type_ == 3 && count >= 1 {
                    if count <= 4 {
                        // Value is inline in the entry
                        let iso_val = if endian == "<" {
                            u16::from_le_bytes([data[entry_pos + 8], data[entry_pos + 9]])
                        } else {
                            u16::from_be_bytes([data[entry_pos + 8], data[entry_pos + 9]])
                        };
                        if iso_val > 0 { result.iso_speed = Some(iso_val.to_string()); }
                    } else if (value as usize) + 2 <= data.len() {
                        let iso_val = if endian == "<" {
                            u16::from_le_bytes([data[value as usize], data[value as usize + 1]])
                        } else {
                            u16::from_be_bytes([data[value as usize], data[value as usize + 1]])
                        };
                        if iso_val > 0 { result.iso_speed = Some(iso_val.to_string()); }
                    }
                }
            }
            0x9003 => { // DateTimeOriginal
                if type_ == 2 && count > 0 && count <= 30 {
                    let str_start = if count <= 4 { entry_pos + 8 } else { value as usize };
                    if str_start + count as usize <= data.len() {
                        let s = String::from_utf8_lossy(&data[str_start..str_start + count as usize]);
                        result.date_time_original = Some(s.trim_end_matches('\0').to_string());
                    }
                }
            }
            0x920a => { // FocalLength
                if type_ == 5 && count >= 1 && (value as usize) + 8 <= data.len() {
                    let (num, den) = if endian == "<" {
                        (u32::from_le_bytes([data[value as usize], data[value as usize + 1], data[value as usize + 2], data[value as usize + 3]]),
                         u32::from_le_bytes([data[value as usize + 4], data[value as usize + 5], data[value as usize + 6], data[value as usize + 7]]))
                    } else {
                        (u32::from_be_bytes([data[value as usize], data[value as usize + 1], data[value as usize + 2], data[value as usize + 3]]),
                         u32::from_be_bytes([data[value as usize + 4], data[value as usize + 5], data[value as usize + 6], data[value as usize + 7]]))
                    };
                    if den > 0 {
                        result.focal_length = Some(format!("{}", num / den));
                    }
                }
            }
            0xa434 => { // LensModel
                if type_ == 2 && count > 0 {
                    let max_len = std::cmp::min(count as usize, 100);
                    let str_start = if count <= 4 { entry_pos + 8 } else { value as usize };
                    if str_start + max_len <= data.len() {
                        let s = String::from_utf8_lossy(&data[str_start..str_start + max_len]);
                        let trimmed = s.trim_end_matches('\0').trim();
                        if !trimmed.is_empty() {
                            result.lens_model = Some(trimmed.to_string());
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // Also parse IFD0 for Make/Model
    if result.make.is_none() || result.model.is_none() {
        for i in 0..num_entries {
            let entry_pos = ifd0_pos + 2 + i * 12;
            if entry_pos + 12 > data.len() { break; }

            let tag = if endian == "<" {
                u16::from_le_bytes([data[entry_pos], data[entry_pos + 1]])
            } else {
                u16::from_be_bytes([data[entry_pos], data[entry_pos + 1]])
            };

            let type_ = if endian == "<" {
                u16::from_le_bytes([data[entry_pos + 2], data[entry_pos + 3]])
            } else {
                u16::from_be_bytes([data[entry_pos + 2], data[entry_pos + 3]])
            };

            let count = if endian == "<" {
                u32::from_le_bytes([data[entry_pos + 4], data[entry_pos + 5], data[entry_pos + 6], data[entry_pos + 7]])
            } else {
                u32::from_be_bytes([data[entry_pos + 4], data[entry_pos + 5], data[entry_pos + 6], data[entry_pos + 7]])
            };

            let value = if endian == "<" {
                u32::from_le_bytes([data[entry_pos + 8], data[entry_pos + 9], data[entry_pos + 10], data[entry_pos + 11]])
            } else {
                u32::from_be_bytes([data[entry_pos + 8], data[entry_pos + 9], data[entry_pos + 10], data[entry_pos + 11]])
            };

            match tag {
                0x010f => { // Make
                    if type_ == 2 && count > 0 && count <= 40 {
                        let str_start = if count <= 4 { entry_pos + 8 } else { value as usize };
                        if str_start + count as usize <= data.len() {
                            let s = String::from_utf8_lossy(&data[str_start..str_start + count as usize]);
                            result.make = Some(s.trim_end_matches('\0').to_string());
                        }
                    }
                }
                0x0110 => { // Model
                    if type_ == 2 && count > 0 && count <= 40 {
                        let str_start = if count <= 4 { entry_pos + 8 } else { value as usize };
                        if str_start + count as usize <= data.len() {
                            let s = String::from_utf8_lossy(&data[str_start..str_start + count as usize]);
                            result.model = Some(s.trim_end_matches('\0').to_string());
                        }
                    }
                }
                _ => {}
            }
        }
    }

    Ok(Some(result))
}

fn read_exif_little_exif(path: &Path) -> AppResult<ExifData> {
    let metadata = match Metadata::new_from_path(path) {
        Ok(m) => m,
        Err(_) => return Ok(ExifData::default()),
    };

    let mut result = ExifData::default();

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
        if let Some(pos) = s.find('/') {
            if let (Ok(num), Ok(den)) = (s[..pos].parse::<f64>(), s[pos+1..].parse::<f64>()) {
                if den != 0.0 { return format!("{:.1}", num / den); }
            }
        }
        s
    });

    result.focal_length = get_rat!(ExifTag::FocalLength(vec![])).map(|s| {
        if let Some(pos) = s.find('/') {
            if let (Ok(num), Ok(den)) = (s[..pos].parse::<f64>(), s[pos+1..].parse::<f64>()) {
                if den != 0.0 { return format!("{:.0}", num / den); }
            }
        }
        s
    });

    result.exposure_time = get_rat!(ExifTag::ExposureTime(vec![])).map(|s| {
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
    if let Ok(val) = s.parse::<f64>() {
        if val > 0.0 {
            let scaled = val * 10.0;
            let num = scaled.round() as u32;
            let den = 10u32;
            let gcd = gcd(num, den);
            return Some(uR64 { nominator: num / gcd, denominator: den / gcd });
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
