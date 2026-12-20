//! Nix build operations for dx updates

use crate::{metadata, DxVersionInfo, Result, UpdateError};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Configuration for nix build operations
#[derive(Debug, Clone, Default)]
pub struct BuildFlags {
    pub offline: bool,
    pub impure: bool,
    pub quiet: bool,
    pub verbose: bool,
    pub accept_flake_config: bool,
}

/// Result of building dx from a flake
#[derive(Debug, Clone)]
pub struct BuildResult {
    pub store_path: String,
    pub binary_path: PathBuf,
    pub version_info: DxVersionInfo,
    pub system: String,
}

impl BuildResult {
    /// Extract the store path hash for use in GC root names
    pub fn store_hash(&self) -> String {
        // Extract hash from /nix/store/HASH-name format
        let path = &self.store_path;
        if let Some(start) = path.find("/nix/store/") {
            let hash_part = &path[start + 11..]; // Skip "/nix/store/"
            if let Some(dash) = hash_part.find('-') {
                return hash_part[..dash].to_string();
            }
        }
        // Fallback: use full path hash
        format!("{:x}", md5::compute(path.as_bytes()))
    }
}

/// Build dx from a flake and return build result
pub fn build_flake_dx(flake_path: &Path, flags: &BuildFlags) -> Result<BuildResult> {
    let system = metadata::current_system();
    let attr = format!(".#packages.{}.dx", system);

    if flags.verbose && !flags.quiet {
        eprintln!("Building dx from flake: {}", flake_path.display());
        eprintln!("  Attribute: {attr}");
    }

    let store_path = build_with_nix(flake_path, &attr, flags)?;
    let binary_path = PathBuf::from(&store_path).join("bin/dx");

    // Verify binary exists
    if !binary_path.exists() {
        return Err(UpdateError::BinaryNotFound { path: binary_path });
    }

    // Get version info from the built binary
    let version_info = metadata::get_version_info(&binary_path)?;

    if flags.verbose && !flags.quiet {
        eprintln!(
            "Built dx version: {} (rev: {:?})",
            version_info.pkg_version, version_info.flake_rev
        );
    }

    Ok(BuildResult {
        store_path,
        binary_path,
        version_info,
        system,
    })
}

/// Execute nix build and return the store path
fn build_with_nix(flake_path: &Path, attr: &str, flags: &BuildFlags) -> Result<String> {
    let mut cmd = Command::new("nix");
    cmd.current_dir(flake_path);
    cmd.args(["build", "--no-link", "--print-out-paths"]);

    if flags.quiet {
        cmd.arg("--quiet");
    }

    if flags.offline {
        cmd.arg("--offline");
    }

    if flags.accept_flake_config {
        cmd.arg("--accept-flake-config");
    }

    if flags.impure {
        cmd.arg("--impure");
    }

    cmd.arg(attr);

    if flags.verbose && !flags.quiet {
        eprintln!("Running: {cmd:?}");
    }

    let output = cmd.output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let message = format!(
            "nix build failed:\nstderr: {}\nstdout: {}",
            stderr.trim(),
            stdout.trim()
        );
        return Err(UpdateError::BuildFailed { message });
    }

    let store_path = String::from_utf8_lossy(&output.stdout).trim().to_string();

    if store_path.is_empty() {
        return Err(UpdateError::BuildFailed {
            message: "nix build returned empty store path".to_string(),
        });
    }

    if !store_path.starts_with("/nix/store/") {
        return Err(UpdateError::InvalidStorePath { path: store_path });
    }

    Ok(store_path)
}

/// Check if nix is available
pub fn check_nix_available() -> Result<()> {
    match which::which("nix") {
        Ok(_) => Ok(()),
        Err(_) => Err(UpdateError::NixCommandFailed {
            message: "nix command not found in PATH".to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_flags_default() {
        let flags = BuildFlags::default();
        assert!(!flags.offline);
        assert!(!flags.impure);
        assert!(!flags.quiet);
        assert!(!flags.verbose);
        assert!(!flags.accept_flake_config);
    }

    #[test]
    fn test_store_hash_extraction() {
        let result = BuildResult {
            store_path: "/nix/store/abc123def456-dx-0.1.0".to_string(),
            binary_path: PathBuf::from("/nix/store/abc123def456-dx-0.1.0/bin/dx"),
            version_info: DxVersionInfo {
                pkg_version: "0.1.0".to_string(),
                flake_rev: None,
                build_time: None,
                system: "aarch64-darwin".to_string(),
            },
            system: "aarch64-darwin".to_string(),
        };

        assert_eq!(result.store_hash(), "abc123def456");
    }

    #[test]
    fn test_store_hash_fallback() {
        let result = BuildResult {
            store_path: "invalid-path".to_string(),
            binary_path: PathBuf::from("/tmp/dx"),
            version_info: DxVersionInfo {
                pkg_version: "0.1.0".to_string(),
                flake_rev: None,
                build_time: None,
                system: "aarch64-darwin".to_string(),
            },
            system: "aarch64-darwin".to_string(),
        };

        // Should return MD5 hash of the path
        let hash = result.store_hash();
        assert_eq!(hash.len(), 32); // MD5 hash length
    }
}
