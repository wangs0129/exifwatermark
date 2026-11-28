mod batch;
mod cli;
mod error;
mod exif;
mod font;
mod i18n;
mod tests;
mod watermark;

use std::path::PathBuf;

use anyhow::Context;
use clap::{CommandFactory, FromArgMatches};

use cli::{Cli, Commands};
use i18n::t;

fn main() -> anyhow::Result<()> {
    // Resolve UI language before building help / parsing (--lang peeked from argv)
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
        })
    });

    run_command(command, input)?;
    Ok(())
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

            if files.len() == 1 {
                let output = batch::process_single_add(&files[0], &args)?;
                println!("{}: {}", t("msg.watermark_added"), output.display());
            } else {
                batch::batch_add(&files, &args).context(t("msg.batch_failed"))?;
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
        crate::exif::remove_exif_tags(&output_path).context("Failed to remove EXIF tags")?;
        println!("  → {}", t("msg.exif_removed"));
    }

    Ok(())
}

fn show_exif_for_path(path: &std::path::Path, args: &cli::ShowArgs) -> anyhow::Result<()> {
    let exif = crate::exif::read_exif(path).context(t("msg.read_exif_failed"))?;

    if args.json {
        let json = serde_json::to_string_pretty(&exif).context("Failed to serialize EXIF as JSON")?;
        println!("{}", json);
    } else if let Some(ref fields) = args.field {
        for field in fields.split(',') {
            let field = field.trim();
            match field {
                "make" => println!("Make: {:?}", exif.make),
                "model" => println!("Model: {:?}", exif.model),
                "lens" => println!("Lens: {:?}", exif.lens_model),
                "aperture" => println!("Aperture: {:?}", exif.f_number),
                "focal_length" => println!("Focal Length: {:?}", exif.focal_length),
                "shutter" => println!("Shutter: {:?}", exif.exposure_time),
                "iso" => println!("ISO: {:?}", exif.iso_speed),
                "date" => println!("Date: {:?}", exif.date_time_original),
                _ => eprintln!("  {}: {}", t("msg.unknown_field"), field),
            }
        }
    } else {
        println!("{}: {}", t("msg.exif_header"), path.display());
        println!("─────────────────────────────");
        if let Some(ref make) = exif.make {
            println!("  Make:       {}", make);
        }
        if let Some(ref model) = exif.model {
            println!("  Model:      {}", model);
        }
        if let Some(ref lens) = exif.lens_model {
            println!("  Lens:       {}", lens);
        }
        if let Some(ref aperture) = exif.f_number {
            println!("  Aperture:   f/{}", aperture);
        }
        if let Some(ref fl) = exif.focal_length {
            let num = fl.split(' ').next().unwrap_or(fl);
            println!("  Focal Len:  {}mm", num);
        }
        if let Some(ref shutter) = exif.exposure_time {
            println!(
                "  Shutter:    {}",
                exif::format_shutter_speed_display(shutter)
            );
        }
        if let Some(ref iso) = exif.iso_speed {
            println!("  ISO:        {}", iso);
        }
        if let Some(ref date) = exif.date_time_original {
            println!("  Date:       {}", date);
        }
        if exif.make.is_none() && exif.model.is_none() && exif.lens_model.is_none() {
            println!("  {}", t("msg.no_exif"));
        }
    }

    Ok(())
}
