//! Error types for dx-updater

use std::path::PathBuf;
use thiserror::Error;

pub type Result<T> = std::result::Result<T, UpdateError>;

#[derive(Error, Debug)]
pub enum UpdateError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Home directory not found")]
    HomeDir,

    #[error("Could not find flake.nix in current directory or any parent")]
    FlakeNotFound,

    #[error("Flake path does not exist: {path}")]
    FlakePathNotFound { path: PathBuf },

    #[error("Nix command failed: {message}")]
    NixCommandFailed { message: String },

    #[error("dx binary not found in store path: {path}")]
    BinaryNotFound { path: PathBuf },

    #[error("Failed to get version info from dx binary: {path}")]
    VersionInfoFailed { path: PathBuf },

    #[error("Invalid store path format: {path}")]
    InvalidStorePath { path: String },

    #[error("Another update operation is already in progress")]
    ConcurrentOperation,

    #[error("No previous version available for rollback")]
    NoPreviousVersion,

    #[error("Current installation not found or corrupted")]
    CurrentInstallCorrupted,

    #[error("Permission denied: {message}")]
    PermissionDenied { message: String },

    #[error("Build failed: {message}")]
    BuildFailed { message: String },

    #[error("Install failed: {message}")]
    InstallFailed { message: String },
}

impl UpdateError {
    /// Get the SARIF error code for this error
    pub fn sarif_code(&self) -> &'static str {
        match self {
            Self::Io(_) => "DX_UPDATER_IO",
            Self::Json(_) => "DX_UPDATER_JSON",
            Self::HomeDir => "DX_UPDATER_HOME_DIR",
            Self::FlakeNotFound => "DX_UPDATER_FLAKE_NOT_FOUND",
            Self::FlakePathNotFound { .. } => "DX_UPDATER_FLAKE_PATH_NOT_FOUND",
            Self::NixCommandFailed { .. } => "DX_UPDATER_NIX_COMMAND_FAILED",
            Self::BinaryNotFound { .. } => "DX_UPDATER_BINARY_NOT_FOUND",
            Self::VersionInfoFailed { .. } => "DX_UPDATER_VERSION_INFO_FAILED",
            Self::InvalidStorePath { .. } => "DX_UPDATER_INVALID_STORE_PATH",
            Self::ConcurrentOperation => "DX_UPDATER_CONCURRENT_OPERATION",
            Self::NoPreviousVersion => "DX_UPDATER_NO_PREVIOUS_VERSION",
            Self::CurrentInstallCorrupted => "DX_UPDATER_CURRENT_INSTALL_CORRUPTED",
            Self::PermissionDenied { .. } => "DX_UPDATER_PERMISSION_DENIED",
            Self::BuildFailed { .. } => "DX_UPDATER_BUILD_FAILED",
            Self::InstallFailed { .. } => "DX_UPDATER_INSTALL_FAILED",
        }
    }

    /// Get the SARIF severity level for this error
    pub fn sarif_level(&self) -> &'static str {
        match self {
            Self::Io(_) => "error",
            Self::Json(_) => "error",
            Self::HomeDir => "error",
            Self::FlakeNotFound => "error",
            Self::FlakePathNotFound { .. } => "error",
            Self::NixCommandFailed { .. } => "error",
            Self::BinaryNotFound { .. } => "error",
            Self::VersionInfoFailed { .. } => "warning",
            Self::InvalidStorePath { .. } => "error",
            Self::ConcurrentOperation => "warning",
            Self::NoPreviousVersion => "warning",
            Self::CurrentInstallCorrupted => "error",
            Self::PermissionDenied { .. } => "error",
            Self::BuildFailed { .. } => "error",
            Self::InstallFailed { .. } => "error",
        }
    }
}
