#[cfg(test)]
mod tests {
    use crate::exif::ExifData;
    use crate::watermark::WatermarkOpts;

    #[test]
    fn test_format_watermark_full() {
        let exif = ExifData {
            make: Some("Canon".to_string()),
            model: Some("EOS R5".to_string()),
            lens_model: Some("RF24-70mm f/2.8".to_string()),
            f_number: Some("5.6".to_string()),
            focal_length: Some("50.0 mm".to_string()),
            exposure_time: Some("1/250".to_string()),
            iso_speed: Some("400".to_string()),
            date_time_original: Some("2025:06:15 14:30:22".to_string()),
        };
        let text = exif.format_watermark();
        assert!(text.contains("Canon"));
        assert!(text.contains("EOS R5"));
        assert!(text.contains("RF24-70mm"));
        assert!(text.contains("f/5.6"));
        assert!(text.contains("50.0mm"));
        assert!(text.contains("1/250"));
        assert!(text.contains("ISO 400"));
        assert!(text.contains("2025:06:15"));
        // Should contain separator
        assert!(text.contains(" | "));
    }

    #[test]
    fn test_format_watermark_empty() {
        let exif = ExifData::default();
        let text = exif.format_watermark();
        assert!(text.is_empty());
    }

    #[test]
    fn test_format_watermark_partial() {
        let exif = ExifData {
            make: Some("Sony".to_string()),
            model: Some("A7".to_string()),
            ..Default::default()
        };
        let text = exif.format_watermark();
        assert!(text.contains("Sony"));
        assert!(text.contains("A7"));
    }

    #[test]
    fn test_parse_hex_color_valid() {
        let color = WatermarkOpts::parse_hex_color("#ff0000").unwrap();
        assert_eq!(color[0], 0xff);
        assert_eq!(color[1], 0x00);
        assert_eq!(color[2], 0x00);
        assert_eq!(color[3], 0xff);
    }

    #[test]
    fn test_parse_hex_color_with_alpha() {
        // Format is #RRGGBBAA
        let color = WatermarkOpts::parse_hex_color("#ff000080").unwrap();
        assert_eq!(color[0], 0xff);
        assert_eq!(color[1], 0x00);
        assert_eq!(color[2], 0x00);
        // alpha = 0x80 = 128
        assert_eq!(color[3], 0x80);
    }

    #[test]
    fn test_parse_hex_color_invalid() {
        assert!(WatermarkOpts::parse_hex_color("xyz").is_err());
        assert!(WatermarkOpts::parse_hex_color("#fff").is_err());
    }
}
