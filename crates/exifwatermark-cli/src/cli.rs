use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

/// exifwatermark — EXIF frosted-glass watermark CLI
#[derive(Parser, Debug)]
#[command(name = "exifwatermark")]
#[command(version)]
#[command(propagate_version = true)]
#[command(arg_required_else_help = false)]
pub struct Cli {
    /// Input image file or directory
    #[arg(value_name = "INPUT")]
    pub input: Option<PathBuf>,

    /// List installed font families and exit
    #[arg(long)]
    pub list_fonts: bool,

    /// UI language: en / zh (简体) / zh_TW·zh_HK (繁體) / fr / ru (+ region tags)
    #[arg(short = 'L', long = "lang", visible_alias = "locale", value_name = "LANG")]
    pub lang: Option<String>,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Add frosted-glass EXIF watermark
    Add(AddArgs),
    /// Remove bottom panel (crop) and optional EXIF tags
    Remove(RemoveArgs),
    /// Show EXIF fields for an image
    Show(ShowArgs),
}

#[derive(Args, Debug, Clone)]
pub struct AddArgs {
    /// Panel height in px (0 = auto from font/image size)
    #[arg(short = 'H', long, default_value = "0", value_name = "PX")]
    pub border_height: u32,

    /// Top margin (legacy; usually leave unset)
    #[arg(long, value_name = "PX")]
    pub border_top: Option<u32>,

    /// Horizontal padding of the three zones (0 = auto)
    #[arg(long, value_name = "PX")]
    pub border_side: Option<u32>,

    /// Body font: file path or family name
    #[arg(long, value_name = "PATH|FAMILY")]
    pub font: Option<String>,

    /// Center brand text font (path or family; default serif)
    #[arg(long, value_name = "PATH|FAMILY")]
    pub font_brand: Option<String>,

    /// Body font size hint (≤16 ⇒ auto-scale with image width)
    #[arg(long, default_value = "12", value_name = "PX")]
    pub font_size: u32,

    /// Center brand text size (default ~panel-relative)
    #[arg(long, value_name = "PX")]
    pub font_size_brand: Option<u32>,

    /// Brand logo image (PNG/WebP). Else auto <Brand>.png in CWD
    #[arg(long, value_name = "FILE")]
    pub logo: Option<PathBuf>,

    /// Recolor logo to --text-color (keep alpha)
    #[arg(long, default_value_t = false)]
    pub logo_tint: bool,

    /// Reserved solid border color (hex)
    #[arg(long, default_value = "#000000", value_name = "HEX")]
    pub color: String,

    /// Watermark text color (hex)
    #[arg(long, default_value = "#ffffff", value_name = "HEX")]
    pub text_color: String,

    /// Frosted wash strength 0.0–1.0
    #[arg(long, default_value = "0.7", value_name = "0.0-1.0")]
    pub opacity: f32,

    /// Frost blur multiplier (0 = no blur)
    #[arg(long, default_value = "3", value_name = "N")]
    pub blur_radius: u32,

    /// Output format: jpg|png|webp (default: same as input)
    #[arg(long, value_name = "EXT")]
    pub format: Option<String>,

    /// Overwrite the input file instead of *_watermarked.*
    #[arg(long)]
    pub overwrite: bool,

    /// Copy/write EXIF onto the output
    #[arg(long, default_value = "true", action = clap::ArgAction::SetTrue)]
    pub exif: bool,

    /// Recurse into subdirectories when INPUT is a directory
    #[arg(short, long)]
    pub recursive: bool,

    /// Output path (single-file mode)
    #[arg(short, long, value_name = "FILE")]
    pub output: Option<PathBuf>,

    /// Output directory for batch jobs (`<stem>_watermarked.<ext>`)
    #[arg(short = 'd', long = "output-dir", value_name = "DIR")]
    pub output_dir: Option<PathBuf>,
}

#[derive(Args, Debug, Clone)]
pub struct RemoveArgs {
    /// Pixels to crop from the bottom
    #[arg(short = 'H', long, default_value = "40", value_name = "PX")]
    pub border_height: u32,

    /// Also strip watermark-related EXIF tags
    #[arg(long, default_value = "true", action = clap::ArgAction::SetTrue)]
    pub exif: bool,

    /// Overwrite input instead of writing *_cropped.*
    #[arg(long)]
    pub overwrite: bool,

    /// Recurse when INPUT is a directory
    #[arg(short, long)]
    pub recursive: bool,
}

#[derive(Args, Debug, Clone)]
pub struct ShowArgs {
    /// Print EXIF as pretty JSON
    #[arg(long)]
    pub json: bool,

    /// Comma-separated fields: make,model,lens,aperture,focal_length,shutter,iso,date
    #[arg(short, long, value_name = "FIELDS")]
    pub field: Option<String>,
}
