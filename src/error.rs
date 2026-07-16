use std::fmt;

#[derive(Debug)]
pub enum AppError {
    IoError(std::io::Error),
    AnyhowError(anyhow::Error),
    ImageError(image::ImageError),
    FontError(String),
    ExiftoolError(String),
    ValidationError(String),
    FormatError(String),
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::IoError(e) => write!(f, "IO error: {}", e),
            AppError::AnyhowError(e) => write!(f, "Error: {}", e),
            AppError::ImageError(e) => write!(f, "Image error: {}", e),
            AppError::FontError(msg) => write!(f, "Font error: {}", msg),
            AppError::ExiftoolError(msg) => write!(f, "Exiftool error: {}", msg),
            AppError::ValidationError(msg) => write!(f, "Validation error: {}", msg),
            AppError::FormatError(msg) => write!(f, "Format error: {}", msg),
        }
    }
}

impl std::error::Error for AppError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            AppError::IoError(e) => Some(e),
            AppError::ImageError(e) => Some(e),
            AppError::FontError(_) | AppError::ExiftoolError(_) |
            AppError::ValidationError(_) | AppError::FormatError(_) => None,
            AppError::AnyhowError(_) => None,
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError::IoError(e)
    }
}

impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        AppError::AnyhowError(e)
    }
}

impl From<image::ImageError> for AppError {
    fn from(e: image::ImageError) -> Self {
        AppError::ImageError(e)
    }
}

impl From<ab_glyph::InvalidFont> for AppError {
    fn from(_e: ab_glyph::InvalidFont) -> Self {
        AppError::FontError("Invalid font file".to_string())
    }
}

impl AppError {
    pub fn exit_code(&self) -> i32 {
        match self {
            AppError::ValidationError(_) | AppError::FormatError(_) => 1,
            AppError::ExiftoolError(_) => 2,
            _ => 3,
        }
    }
}

pub type AppResult<T> = std::result::Result<T, AppError>;

impl From<AppError> for std::process::ExitCode {
    fn from(err: AppError) -> Self {
        eprintln!("Error: {}", err);
        std::process::ExitCode::from(err.exit_code() as u8)
    }
}
