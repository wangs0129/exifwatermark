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

    #[test]
    fn test_scale_opts_for_preview_explicit_px() {
        use crate::watermark::scale_opts_for_preview;
        let opts = WatermarkOpts {
            border_bottom: 80,
            border_side: 20,
            font_path: std::path::PathBuf::from("x"),
            font_brand_path: std::path::PathBuf::from("x"),
            font_size: 40,
            font_size_brand: Some(48),
            logo: None,
            logo_tint: false,
            text_color: image::Rgba([255, 255, 255, 255]),
            opacity: 0.7,
            blur_radius: 3,
        };
        let scaled = scale_opts_for_preview(&opts, 4000, 1000);
        assert_eq!(scaled.border_bottom, 20);
        assert_eq!(scaled.border_side, 5);
        assert_eq!(scaled.font_size, 10);
        assert_eq!(scaled.font_size_brand, Some(12));
    }

    #[test]
    fn test_scale_opts_keeps_auto_font() {
        use crate::watermark::scale_opts_for_preview;
        let opts = WatermarkOpts {
            border_bottom: 0,
            border_side: 0,
            font_path: std::path::PathBuf::from("x"),
            font_brand_path: std::path::PathBuf::from("x"),
            font_size: 12,
            font_size_brand: None,
            logo: None,
            logo_tint: false,
            text_color: image::Rgba([255, 255, 255, 255]),
            opacity: 0.7,
            blur_radius: 3,
        };
        let scaled = scale_opts_for_preview(&opts, 4000, 1000);
        assert_eq!(scaled.font_size, 12);
        assert_eq!(scaled.border_bottom, 0);
    }

    #[test]
    fn test_batch_output_dir_path() {
        use crate::batch::determine_output_path;
        use crate::watermark::OutputOptions;
        let input = std::path::Path::new("/photos/a.jpg");
        let opts = OutputOptions {
            output_dir: Some(std::path::PathBuf::from("/out")),
            ..Default::default()
        };
        let p = determine_output_path(input, &opts, true).unwrap();
        assert_eq!(p, std::path::PathBuf::from("/out/a_watermarked.jpg"));
    }

    #[test]
    fn test_batch_ignores_single_file_output() {
        use crate::batch::determine_output_path;
        use crate::watermark::OutputOptions;
        let input = std::path::Path::new("/photos/a.jpg");
        let opts = OutputOptions {
            output: Some(std::path::PathBuf::from("/tmp/one.png")),
            ..Default::default()
        };
        let p = determine_output_path(input, &opts, true).unwrap();
        assert_eq!(p, std::path::PathBuf::from("/photos/a_watermarked.jpg"));
    }
}
