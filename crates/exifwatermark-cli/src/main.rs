mod cli;
mod i18n;

use std::path::PathBuf;

use anyhow::Context;
use clap::{CommandFactory, FromArgMatches};

use cli::{Cli, Commands};
use exifwatermark::batch;
use exifwatermark::exif;
use exifwatermark::font;
use exifwatermark::watermark::{OutputOptions, WatermarkOpts, WatermarkSettings};
use i18n::t;

fn main() -> anyhow::Result<()> {
    i18n::set_lang(i18n::detect_lang());

    let cmd = i18n::localize_command(Cli::command());
    let matches = cmd.get_matches();
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());

    if cli.list_fonts {
        let families = font::list_font_families().context(t("msg.list_fonts_failed"))?;
        for name in families {
            println!("{}", name);
        }
        return Ok(());
    }

    let input = cli
        .input
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("{}", t("msg.input_required")))?;

    let command = cli.command.unwrap_or_else(|| {
        Commands::Add(cli::AddArgs {
            border_height: 0,
            border_top: None,
            border_side: None,
            font: None,
            font_brand: None,
            font_size: 12,
            font_size_brand: None,
            logo: None,
            logo_tint: false,
            color: "#000000".to_string(),
            text_color: "#ffffff".to_string(),
            opacity: 0.7,
            blur_radius: 3,
            format: None,
            overwrite: false,
            exif: true,
            recursive: false,
            output: None,
            output_dir: None,
        })
    });

    run_command(command, input)?;
    Ok(())
}

fn settings_from_add(args: &cli::AddArgs) -> WatermarkSettings {
    WatermarkSettings {
        border_height: args.border_height,
        border_side: args.border_side,
        font: args.font.clone(),
        font_brand: args.font_brand.clone(),
        font_size: args.font_size,
        font_size_brand: args.font_size_brand,
        logo: args.logo.clone(),
        logo_tint: args.logo_tint,
        color: args.color.clone(),
        text_color: args.text_color.clone(),
        opacity: args.opacity,
        blur_radius: args.blur_radius,
    }
}

fn output_from_add(args: &cli::AddArgs) -> OutputOptions {
    OutputOptions {
        output: args.output.clone(),
        output_dir: args.output_dir.clone(),
        overwrite: args.overwrite,
        format: args.format.clone(),
        write_exif: args.exif,
    }
}

fn run_command(command: Commands, input_path: &PathBuf) -> anyhow::Result<()> {
    match command {
        Commands::Add(args) => {
            let files = batch::find_images(input_path, args.recursive)
                .context(t("msg.find_failed"))?;

            if files.is_empty() {
                eprintln!("{}: {}", t("msg.no_images"), input_path.display());
                std::process::exit(1);
            }

            let opts = WatermarkOpts::from_settings(&settings_from_add(&args))
                .map_err(|e| anyhow::anyhow!("{}", e))?;
            let mut output = output_from_add(&args);
            let batch_mode = files.len() > 1;
            if batch_mode {
                if let Some(ref p) = output.output {
                    if p.is_dir() && output.output_dir.is_none() {
                        output.output_dir = Some(p.clone());
                        output.output = None;
                    }
                }
            }

            if files.len() == 1 {
                let out = batch::process_single_add(&files[0], &opts, &output, false)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}: {}", t("msg.watermark_added"), out.display());
            } else {
                if let Some(ref dir) = output.output_dir {
                    println!("{}: {}", t("msg.output_dir"), dir.display());
                }
                for path in &files {
                    println!("Processing: {}", path.display());
                    match batch::process_single_add(path, &opts, &output, true) {
                        Ok(out) => println!("  → Saved to: {}", out.display()),
                        Err(e) => eprintln!("  ✗ Error: {}", e),
                    }
                }
            }
        }
        Commands::Remove(args) => {
            let files = batch::find_images(input_path, args.recursive)
                .context(t("msg.find_failed"))?;

            if files.is_empty() {
                eprintln!("{}: {}", t("msg.no_images"), input_path.display());
                std::process::exit(1);
            }

            for file in &files {
                println!("{}: {}", t("msg.removing"), file.display());
                remove_watermark_file(file, &args)?;
            }
        }
        Commands::Show(args) => {
            show_exif_for_path(input_path, &args)?;
        }
    }

    Ok(())
}

fn remove_watermark_file(path: &PathBuf, args: &cli::RemoveArgs) -> anyhow::Result<()> {
    use image::{DynamicImage, GenericImage, GenericImageView, ImageBuffer, Rgba};

    let img = image::open(path)?;
    let (w, h) = img.dimensions();
    let border_h = args.border_height;

    if h <= border_h {
        eprintln!(
            "  {} ({}x{} < {} border)",
            t("msg.img_too_small"),
            w,
            h,
            border_h
        );
        return Ok(());
    }

    let new_h = h - border_h;
    let mut cropped = ImageBuffer::<Rgba<u8>, Vec<u8>>::new(w, new_h);
    let _ = cropped.copy_from(&img.to_rgba8(), 0, 0);

    let output_path = if args.overwrite {
        path.clone()
    } else {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output");
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("jpg");
        path.parent()
            .unwrap_or(&PathBuf::from("."))
            .join(format!("{}_cropped.{}", stem, ext))
    };

    let ext = output_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_lowercase();

    let dyn_img = DynamicImage::ImageRgba8(cropped);

    match ext.as_str() {
        "jpg" | "jpeg" => {
            dyn_img
                .save_with_format(&output_path, image::ImageFormat::Jpeg)
                .context("Failed to save cropped image")?;
        }
        "webp" => {
            dyn_img
                .save_with_format(&output_path, image::ImageFormat::WebP)
                .context("Failed to save cropped image")?;
        }
        _ => {
            dyn_img
                .save(&output_path)
                .context("Failed to save cropped image")?;
        }
    }

    println!("  → {}: {}", t("msg.saved_cropped"), output_path.display());

    if args.exif {
        exif::remove_exif_tags(&output_path).context("Failed to remove EXIF tags")?;
        println!("  → {}", t("msg.exif_removed"));
    }

    Ok(())
}

fn show_exif_for_path(path: &std::path::Path, args: &cli::ShowArgs) -> anyhow::Result<()> {
    let data = exif::read_exif(path).context(t("msg.read_exif_failed"))?;

    if args.json {
        let json = serde_json::to_string_pretty(&data).context("Failed to serialize EXIF as JSON")?;
        println!("{}", json);
    } else if let Some(ref fields) = args.field {
        for field in fields.split(',') {
            let field = field.trim();
            match field {
                "make" => println!("Make: {:?}", data.make),
                "model" => println!("Model: {:?}", data.model),
                "lens" => println!("Lens: {:?}", data.lens_model),
                "aperture" => println!("Aperture: {:?}", data.f_number),
                "focal_length" => println!("Focal Length: {:?}", data.focal_length),
                "shutter" => println!("Shutter: {:?}", data.exposure_time),
                "iso" => println!("ISO: {:?}", data.iso_speed),
                "date" => println!("Date: {:?}", data.date_time_original),
                _ => eprintln!("  {}: {}", t("msg.unknown_field"), field),
            }
        }
    } else {
        println!("{}: {}", t("msg.exif_header"), path.display());
        println!("─────────────────────────────");
        if let Some(ref make) = data.make {
            println!("  Make:       {}", make);
        }
        if let Some(ref model) = data.model {
            println!("  Model:      {}", model);
        }
        if let Some(ref lens) = data.lens_model {
            println!("  Lens:       {}", lens);
        }
        if let Some(ref aperture) = data.f_number {
            println!("  Aperture:   f/{}", aperture);
        }
        if let Some(ref fl) = data.focal_length {
            let num = fl.split(' ').next().unwrap_or(fl);
            println!("  Focal Len:  {}mm", num);
        }
        if let Some(ref shutter) = data.exposure_time {
            println!(
                "  Shutter:    {}",
                exif::format_shutter_speed_display(shutter)
            );
        }
        if let Some(ref iso) = data.iso_speed {
            println!("  ISO:        {}", iso);
        }
        if let Some(ref date) = data.date_time_original {
            println!("  Date:       {}", date);
        }
        if data.make.is_none() && data.model.is_none() && data.lens_model.is_none() {
            println!("  {}", t("msg.no_exif"));
        }
    }

    Ok(())
}
