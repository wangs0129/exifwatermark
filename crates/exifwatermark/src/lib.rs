//! Core library for EXIF frosted-glass watermarks.
//!
//! Used by the CLI and the Tauri GUI — both are thin shells over this crate.

pub mod batch;
pub mod error;
pub mod exif;
pub mod font;
pub mod watermark;

#[cfg(test)]
mod tests;

pub use error::{AppError, AppResult};
pub use watermark::{
    add_watermark_with_opts, apply_watermark_in_memory, encode_jpeg, load_preview_source,
    render_preview_jpeg,
    scale_opts_for_preview, BorderSizes, OutputOptions, PreviewSource, WatermarkOpts,
    WatermarkSettings, PREVIEW_MAX_EDGE,
};
