//! Flake discovery and metadata

use crate::{Result, UpdateError};
use std::path::{Path, PathBuf};

/// Information about a flake
#[derive(Debug, Clone)]
pub struct FlakeInfo {
    pub path: PathBuf,
    pub is_git_repo: bool,
}

/// Find the root of a Nix flake by searching for flake.nix
pub fn find_flake_root(explicit_path: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(path) = explicit_path {
        let flake_path = if path.join("flake.nix").exists() {
            path
        } else if path.file_name() == Some("flake.nix".as_ref()) {
            path.parent().unwrap().to_path_buf()
        } else {
            return Err(UpdateError::FlakePathNotFound { path });
        };

        return Ok(flake_path);
    }

    // Search upward from current directory
    let mut current = std::env::current_dir()?;

    loop {
        let flake_nix = current.join("flake.nix");
        if flake_nix.exists() {
            return Ok(current);
        }

        // Move to parent directory
        if let Some(parent) = current.parent() {
            current = parent.to_path_buf();
        } else {
            break;
        }
    }

    Err(UpdateError::FlakeNotFound)
}

/// Get information about a flake
pub fn get_flake_info(flake_path: &Path) -> Result<FlakeInfo> {
    if !flake_path.exists() {
        return Err(UpdateError::FlakePathNotFound {
            path: flake_path.to_path_buf(),
        });
    }

    let flake_nix = flake_path.join("flake.nix");
    if !flake_nix.exists() {
        return Err(UpdateError::FlakePathNotFound {
            path: flake_path.to_path_buf(),
        });
    }

    // Check if this is a git repository
    let is_git_repo = flake_path.join(".git").exists();

    Ok(FlakeInfo {
        path: flake_path.to_path_buf(),
        is_git_repo,
    })
}

/// Validate that a flake contains a dx package
pub fn validate_dx_flake(flake_path: &Path) -> Result<()> {
    let system = crate::metadata::current_system();
    let attr = format!(".#packages.{}.dx", system);

    // Use nix eval to check if the attribute exists
    let output = std::process::Command::new("nix")
        .args(["eval", "--quiet", "--no-warn-dirty", &attr])
        .current_dir(flake_path)
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(UpdateError::NixCommandFailed {
            message: format!("dx package not found in flake: {}", stderr.trim()),
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_find_flake_root_explicit() {
        let temp_dir = TempDir::new().unwrap();
        let flake_path = temp_dir.path().join("flake.nix");
        fs::write(&flake_path, "{}").unwrap();

        // Test with directory path
        let result = find_flake_root(Some(temp_dir.path().to_path_buf()));
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), temp_dir.path());

        // Test with flake.nix path
        let result = find_flake_root(Some(flake_path));
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), temp_dir.path());
    }

    #[test]
    fn test_find_flake_root_not_found() {
        let temp_dir = TempDir::new().unwrap();
        let result = find_flake_root(Some(temp_dir.path().to_path_buf()));
        assert!(matches!(result, Err(UpdateError::FlakePathNotFound { .. })));
    }

    #[test]
    fn test_get_flake_info() {
        let temp_dir = TempDir::new().unwrap();
        let flake_path = temp_dir.path().join("flake.nix");
        fs::write(&flake_path, "{}").unwrap();

        let info = get_flake_info(temp_dir.path()).unwrap();
        assert_eq!(info.path, temp_dir.path());
        assert!(!info.is_git_repo); // No .git directory

        // Create .git directory
        fs::create_dir(temp_dir.path().join(".git")).unwrap();
        let info = get_flake_info(temp_dir.path()).unwrap();
        assert!(info.is_git_repo);
    }
}
