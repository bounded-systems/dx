//! Error types for dx ecosystem

use std::fmt;

/// Common error type for dx operations
#[derive(Debug)]
pub enum DxError {
    Config(String),
    Cache(String),
    Routing(String),
    Nix(String),
    IO(std::io::Error),
}

impl fmt::Display for DxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DxError::Config(msg) => write!(f, "Configuration error: {}", msg),
            DxError::Cache(msg) => write!(f, "Cache error: {}", msg),
            DxError::Routing(msg) => write!(f, "Routing error: {}", msg),
            DxError::Nix(msg) => write!(f, "Nix error: {}", msg),
            DxError::IO(err) => write!(f, "IO error: {}", err),
        }
    }
}

impl std::error::Error for DxError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            DxError::IO(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for DxError {
    fn from(err: std::io::Error) -> Self {
        DxError::IO(err)
    }
}

pub type Result<T> = std::result::Result<T, DxError>;
