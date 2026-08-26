use clap::{Parser, Subcommand, Args};
use std::path::PathBuf;

/// exifwatermark - Add EXIF information watermark to images
#[derive(Parser, Debug)]
#[command(name = "exifwatermark")]
#[command(about = "Add EXIF information watermark to images")]
#[command(version)]
pub struct Cli {
    /// Input file or directory path
    pub input: PathBuf,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Add watermark to image(s)
    Add(AddArgs),
    /// Remove watermark from image(s)
    Remove(RemoveArgs),
    /// Show EXIF information of image(s)
    Show(ShowArgs),
}

#[derive(Args, Debug, Clone)]
pub struct AddArgs {
    /// Bottom border height in pixels (default: 40)
    #[arg(short = 'H', long, default_value = "40")]
    pub border_height: u32,

    /// Top border height in pixels (default: auto)
    #[arg(long)]
    pub border_top: Option<u32>,

    /// Side border width in pixels (default: auto)
    #[arg(long)]
    pub border_side: Option<u32>,

    /// Font file path (auto-detect if not specified)
    #[arg(long)]
    pub font: Option<PathBuf>,

    /// Font size in pixels (default: 12)
    #[arg(long, default_value = "12")]
    pub font_size: u32,

    /// Border background color in hex (default: #000000)
    #[arg(long, default_value = "#000000")]
    pub color: String,

    /// Text color in hex (default: #ffffff)
    #[arg(long, default_value = "#ffffff")]
    pub text_color: String,

    /// Border opacity 0.0-1.0 (default: 0.7)
    #[arg(long, default_value = "0.7")]
    pub opacity: f32,

    /// Blur radius for frosted glass effect (default: 3)
    #[arg(long, default_value = "3")]
    pub blur_radius: u32,

    /// Output format: jpg, png, webp (default: same as input)
    #[arg(long)]
    pub format: Option<String>,

    /// Overwrite original file (default: create *_watermarked.ext)
    #[arg(long)]
    pub overwrite: bool,

    /// Write EXIF data (default: enabled)
    #[arg(long, default_value = "true", action = clap::ArgAction::SetTrue)]
    pub exif: bool,

    /// Process directories recursively
    #[arg(short, long)]
    pub recursive: bool,

    /// Output file path (single file mode)
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

#[derive(Args, Debug, Clone)]
pub struct RemoveArgs {
    /// Border height in pixels to remove (default: 40)
    #[arg(short = 'H', long, default_value = "40")]
    pub border_height: u32,

    /// Remove EXIF data (default: enabled)
    #[arg(long, default_value = "true", action = clap::ArgAction::SetTrue)]
    pub exif: bool,

    /// Overwrite original file
    #[arg(long)]
    pub overwrite: bool,

    /// Process directories recursively
    #[arg(short, long)]
    pub recursive: bool,
}

#[derive(Args, Debug, Clone)]
pub struct ShowArgs {
    /// Output in JSON format
    #[arg(long)]
    pub json: bool,

    /// Show only specific field(s), comma-separated
    #[arg(short, long)]
    pub field: Option<String>,
}
