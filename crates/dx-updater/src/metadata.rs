//! Metadata management for dx installations

use crate::{Result, UpdateError};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Metadata about the currently installed dx binary
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DxInstallMeta {
    pub installed_store_path: String,
    pub version: String,
    pub git_rev: Option<String>,
    pub installed_at: DateTime<Utc>,
    pub install_method: InstallMethod,
    pub system: String,
    pub previous_store_path: Option<String>,
}

/// How dx was installed
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum InstallMethod {
    NixFlake,
    Copy,
    Unknown,
}

/// Version information extracted from a dx binary
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DxVersionInfo {
    pub pkg_version: String,
    pub flake_rev: Option<String>,
    pub build_time: Option<String>,
    pub system: String,
}

/// Status of an update check
#[derive(Debug, Clone, PartialEq)]
pub enum UpdateStatus {
    UpToDate,
    UpdateAvailable {
        current_version: String,
        new_version: String,
        current_rev: Option<String>,
        new_rev: Option<String>,
    },
    NoCurrentInstall,
}

impl UpdateStatus {
    /// Get exit code for this status
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::UpToDate => 0,
            Self::UpdateAvailable { .. } => 20, // Update available
            Self::NoCurrentInstall => 20,       // Treat as update available
        }
    }

    /// Check if an update is available
    pub fn needs_update(&self) -> bool {
        !matches!(self, Self::UpToDate)
    }
}

/// Get the current system architecture string
pub fn current_system() -> String {
    let triple = target_lexicon::HOST;
    match (triple.architecture, triple.operating_system) {
        (target_lexicon::Architecture::X86_64, target_lexicon::OperatingSystem::Linux) => {
            "x86_64-linux".to_string()
        }
        (target_lexicon::Architecture::Aarch64(_), target_lexicon::OperatingSystem::Linux) => {
            "aarch64-linux".to_string()
        }
        (target_lexicon::Architecture::X86_64, target_lexicon::OperatingSystem::MacOSX { .. }) => {
            "x86_64-darwin".to_string()
        }
        (
            target_lexicon::Architecture::Aarch64(_),
            target_lexicon::OperatingSystem::MacOSX { .. },
        ) => "aarch64-darwin".to_string(),
        _ => format!("{}", triple),
    }
}

/// Get metadata about the currently installed dx binary
pub fn current_installed_metadata(metadata_path: &Path) -> Result<DxInstallMeta> {
    if !metadata_path.exists() {
        // Try to detect a manually installed dx
        return detect_manual_install();
    }

    let content = std::fs::read_to_string(metadata_path)?;
    let metadata: DxInstallMeta = serde_json::from_str(&content)?;

    // Verify the installation still exists
    if !Path::new(&metadata.installed_store_path).exists() {
        return Err(UpdateError::CurrentInstallCorrupted);
    }

    Ok(metadata)
}

/// Try to detect a manually installed dx binary
fn detect_manual_install() -> Result<DxInstallMeta> {
    let home_dir = home::home_dir().ok_or(UpdateError::HomeDir)?;
    let dx_path = home_dir.join(".local/bin/dx");

    if !dx_path.exists() {
        return Err(UpdateError::CurrentInstallCorrupted);
    }

    // Try to get version info from the binary
    let version_info = get_version_info(&dx_path)?;

    // Try to resolve to store path if it's a symlink
    let store_path = if dx_path.is_symlink() {
        let target = std::fs::read_link(&dx_path)?;
        if target.to_string_lossy().starts_with("/nix/store") {
            target.to_string_lossy().to_string()
        } else {
            dx_path.to_string_lossy().to_string()
        }
    } else {
        dx_path.to_string_lossy().to_string()
    };

    Ok(DxInstallMeta {
        installed_store_path: store_path,
        version: version_info.pkg_version,
        git_rev: version_info.flake_rev,
        installed_at: Utc::now(),
        install_method: InstallMethod::Unknown,
        system: version_info.system,
        previous_store_path: None,
    })
}

/// Get version information from a dx binary
pub fn get_version_info(binary_path: &Path) -> Result<DxVersionInfo> {
    let output = std::process::Command::new(binary_path)
        .args(["--version", "--json"])
        .output()
        .map_err(|_| UpdateError::VersionInfoFailed {
            path: binary_path.to_path_buf(),
        })?;

    if !output.status.success() {
        return Err(UpdateError::VersionInfoFailed {
            path: binary_path.to_path_buf(),
        });
    }

    let version_str = String::from_utf8_lossy(&output.stdout);
    let version_info: DxVersionInfo =
        serde_json::from_str(&version_str).map_err(|_| UpdateError::VersionInfoFailed {
            path: binary_path.to_path_buf(),
        })?;

    Ok(version_info)
}

/// Compare current installation with a build candidate
pub fn compare(current: &DxInstallMeta, candidate_info: &DxVersionInfo) -> UpdateStatus {
    // Compare git revisions first if available
    if let (Some(current_rev), Some(new_rev)) = (&current.git_rev, &candidate_info.flake_rev) {
        if current_rev != new_rev {
            return UpdateStatus::UpdateAvailable {
                current_version: current.version.clone(),
                new_version: candidate_info.pkg_version.clone(),
                current_rev: Some(current_rev.clone()),
                new_rev: Some(new_rev.clone()),
            };
        }
    }

    // Fall back to version comparison
    if current.version != candidate_info.pkg_version {
        return UpdateStatus::UpdateAvailable {
            current_version: current.version.clone(),
            new_version: candidate_info.pkg_version.clone(),
            current_rev: current.git_rev.clone(),
            new_rev: candidate_info.flake_rev.clone(),
        };
    }

    UpdateStatus::UpToDate
}

/// Save installation metadata
pub fn save_metadata(metadata: &DxInstallMeta, metadata_path: &Path) -> Result<()> {
    // Ensure parent directory exists
    if let Some(parent) = metadata_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let content = serde_json::to_string_pretty(metadata)?;
    std::fs::write(metadata_path, content)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_update_status_exit_codes() {
        assert_eq!(UpdateStatus::UpToDate.exit_code(), 0);
        assert_eq!(
            UpdateStatus::UpdateAvailable {
                current_version: "0.1.0".to_string(),
                new_version: "0.1.1".to_string(),
                current_rev: None,
                new_rev: None,
            }
            .exit_code(),
            20
        );
        assert_eq!(UpdateStatus::NoCurrentInstall.exit_code(), 20);
    }

    #[test]
    fn test_needs_update() {
        assert!(!UpdateStatus::UpToDate.needs_update());
        assert!(UpdateStatus::UpdateAvailable {
            current_version: "0.1.0".to_string(),
            new_version: "0.1.1".to_string(),
            current_rev: None,
            new_rev: None,
        }
        .needs_update());
        assert!(UpdateStatus::NoCurrentInstall.needs_update());
    }

    #[test]
    fn test_compare_versions() {
        let current = DxInstallMeta {
            installed_store_path: "/nix/store/old".to_string(),
            version: "0.1.0".to_string(),
            git_rev: Some("abc123".to_string()),
            installed_at: Utc::now(),
            install_method: InstallMethod::NixFlake,
            system: "aarch64-darwin".to_string(),
            previous_store_path: None,
        };

        let candidate_same = DxVersionInfo {
            pkg_version: "0.1.0".to_string(),
            flake_rev: Some("abc123".to_string()),
            build_time: None,
            system: "aarch64-darwin".to_string(),
        };

        let candidate_new = DxVersionInfo {
            pkg_version: "0.1.0".to_string(),
            flake_rev: Some("def456".to_string()),
            build_time: None,
            system: "aarch64-darwin".to_string(),
        };

        assert_eq!(compare(&current, &candidate_same), UpdateStatus::UpToDate);
        assert!(matches!(
            compare(&current, &candidate_new),
            UpdateStatus::UpdateAvailable { .. }
        ));
    }
}
