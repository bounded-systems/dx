use std::fmt;
use thiserror::Error;

/// Stable error codes for dx CLI operations
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DxErrorCode {
    /// Extension not found or not installed
    DXE1001,
    /// Command not found within extension
    DXE1002,
    /// Permission denied / not executable
    DXE1006,
    /// Execution failed (spawn/exec error)
    DXE1007,
    /// Invalid command spec (bad format)
    DXE1010,
    /// No command provided
    DXE1011,
    /// Refuse to run as root
    DXE1012,
    /// Process detection failed
    DXE1020,
    /// Invalid process output encoding
    DXE1021,
}

impl fmt::Display for DxErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DXE1001 => write!(f, "DXE1001"),
            Self::DXE1002 => write!(f, "DXE1002"),
            Self::DXE1006 => write!(f, "DXE1006"),
            Self::DXE1007 => write!(f, "DXE1007"),
            Self::DXE1010 => write!(f, "DXE1010"),
            Self::DXE1011 => write!(f, "DXE1011"),
            Self::DXE1012 => write!(f, "DXE1012"),
            Self::DXE1020 => write!(f, "DXE1020"),
            Self::DXE1021 => write!(f, "DXE1021"),
        }
    }
}

/// Main error type for dx operations
#[derive(Debug, Clone, Error)]
pub struct DxError {
    pub code: DxErrorCode,
    pub short: String,
    pub long: Option<String>,
    pub uri: Option<String>,
}

impl DxError {
    pub fn new(code: DxErrorCode, short: impl Into<String>) -> Self {
        Self {
            code,
            short: short.into(),
            long: None,
            uri: None,
        }
    }

    pub fn with_long(mut self, long: impl Into<String>) -> Self {
        self.long = Some(long.into());
        self
    }

    pub fn with_uri(mut self, uri: impl Into<String>) -> Self {
        self.uri = Some(uri.into());
        self
    }

    /// Extension not found error
    pub fn extension_not_found(ext: &str) -> Self {
        Self::new(
            DxErrorCode::DXE1001,
            format!("Extension '{}' not found", ext),
        )
        .with_long(format!(
            "No extension named '{}' is installed or available. Use 'dx ext install {}' to install it.",
            ext, ext
        ))
    }

    /// Command not found within extension
    pub fn command_not_found(ext: &str, cmd: &str) -> Self {
        Self::new(
            DxErrorCode::DXE1002,
            format!("Command '{}' not found in extension '{}'", cmd, ext),
        )
        .with_long(format!(
            "Extension '{}' is installed but does not provide command '{}'. Use 'dx ext list' to see available commands.",
            ext, cmd
        ))
    }

    /// Lock file write attempted without permission
    pub fn lock_write_attempted() -> Self {
        Self::new(
            DxErrorCode::DXE1002,
            "Lock file write attempted without --commit-lock-file",
        )
        .with_long(
            "Use --commit-lock-file to allow lock updates, or run: dx run tool nix flake lock --commit-lock-file",
        )
    }

    /// Permission denied / not executable
    pub fn permission_denied(path: &std::path::Path) -> Self {
        Self::new(DxErrorCode::DXE1006, "Permission denied".to_string())
            .with_long(format!(
                "File exists but is not executable: {}",
                path.display()
            ))
            .with_uri(path.to_string_lossy().to_string())
    }

    /// Execution failed
    pub fn execution_failed(err: &std::io::Error) -> Self {
        Self::new(DxErrorCode::DXE1007, "Execution failed".to_string())
            .with_long(format!("Failed to spawn or execute command: {}", err))
    }

    /// Invalid command spec
    pub fn invalid_command_spec(spec: &str) -> Self {
        Self::new(
            DxErrorCode::DXE1010,
            format!("Invalid command spec: '{}'", spec),
        )
        .with_long(
            "Command spec must be in format 'cmd' or 'ext:cmd' with non-empty parts".to_string(),
        )
    }

    /// No command provided
    pub fn no_command_provided() -> Self {
        Self::new(DxErrorCode::DXE1011, "No command provided".to_string()).with_long(
            "Specify a command to run, or use 'dx help' for usage information".to_string(),
        )
    }

    /// Refuse to run as root
    pub fn refuse_root() -> Self {
        Self::new(DxErrorCode::DXE1012, "Refuse to run as root".to_string()).with_long(
            "Running as root is unsafe. Set DX_ALLOW_ROOT=1 to override this check".to_string(),
        )
    }

    /// Command execution failed
    /// Process detection failed
    pub fn process_detection_failed(msg: impl Into<String>) -> Self {
        Self::new(DxErrorCode::DXE1020, msg.into())
    }

    /// Invalid process output encoding
    pub fn invalid_process_output(msg: impl Into<String>) -> Self {
        Self::new(DxErrorCode::DXE1021, msg.into())
    }

    /// Command execution failed
    pub fn command_failed(command: &str, error: &str) -> Self {
        Self::new(
            DxErrorCode::DXE1007,
            format!("Command '{}' failed", command),
        )
        .with_long(format!(
            "Command '{}' failed with error: {}",
            command, error
        ))
    }
}

impl fmt::Display for DxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.short)
    }
}

/// Enable conversion from generic boxed errors for ? operator compatibility
impl From<Box<dyn std::error::Error>> for DxError {
    fn from(err: Box<dyn std::error::Error>) -> Self {
        Self::new(DxErrorCode::DXE1001, err.to_string())
    }
}

/// Enable conversion from anyhow errors
impl From<anyhow::Error> for DxError {
    fn from(err: anyhow::Error) -> Self {
        Self::new(DxErrorCode::DXE1010, err.to_string())
    }
}

/// Enable conversion from IO errors
impl From<std::io::Error> for DxError {
    fn from(err: std::io::Error) -> Self {
        Self::new(DxErrorCode::DXE1007, err.to_string())
    }
}

pub type Result<T> = std::result::Result<T, DxError>;
