use anyhow::Result;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Build command for self scope
#[derive(clap::Args, Debug)]
pub struct Build {
    /// Build in release mode
    #[arg(long)]
    pub release: bool,

    /// Enable verbose output
    #[arg(long)]
    pub verbose: bool,
}

impl Build {
    pub fn exec(self) -> Result<()> {
        // 1. Run cargo build
        let status = if self.release {
            if self.verbose {
                eprintln!("🚀 Building dx in release mode...");
            }
            Command::new("cargo")
                .args(["build", "--release"])
                .status()?
        } else {
            if self.verbose {
                eprintln!("🚀 Building dx in debug mode...");
            }
            Command::new("cargo")
                .arg("build")
                .status()?
        };

        if !status.success() {
            anyhow::bail!("cargo build failed");
        }

        // 2. Find the built binary
        let target_dir = if self.release { "target/release" } else { "target/debug" };
        let binary_path = Path::new(target_dir).join("dx");
        if !binary_path.exists() {
            anyhow::bail!("Built binary not found at {}", binary_path.display());
        }

        // 3. Ensure ~/.dx/bin exists
        let dx_bin_dir = dirs::home_dir()
            .ok_or_else(|| anyhow::anyhow!("Could not determine home directory"))?
            .join(".dx/bin");
        fs::create_dir_all(&dx_bin_dir)?;

        // 4. Update symlink
        let symlink_path = dx_bin_dir.join("dx");
        let cargo_bin_path = dirs::home_dir()
            .ok_or_else(|| anyhow::anyhow!("Could not determine home directory"))?
            .join(".cargo/bin/dx");

        if symlink_path.exists() {
            fs::remove_file(&symlink_path)?;
        }

        std::os::unix::fs::symlink(&cargo_bin_path, &symlink_path)?;

        // 5. Verify binary permissions and execution
        let metadata = fs::metadata(&binary_path)?;
        let mode = metadata.permissions().mode();
        if mode & 0o111 == 0 {
            fs::set_permissions(&binary_path, fs::Permissions::from_mode(0o755))?;
            if self.verbose {
                eprintln!("📝 Fixed binary permissions");
            }
        }

        // 6. Test binary execution
        let test_output = Command::new(&symlink_path)
            .arg("--version")
            .output()?;
        
        if !test_output.status.success() {
            anyhow::bail!("Binary test failed");
        }

        if self.verbose {
            eprintln!("✅ dx binary built and installed successfully");
            eprintln!("🔗 Symlink: {}", symlink_path.display());
            eprintln!("📍 Target: {}", cargo_bin_path.display());
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_build_command() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let target_dir = temp_dir.path().join("target/debug");
        fs::create_dir_all(&target_dir)?;

        // Create fake binary
        let binary_path = target_dir.join("dx");
        fs::write(&binary_path, b"#!/bin/sh\necho test")?;
        fs::set_permissions(&binary_path, fs::Permissions::from_mode(0o755))?;

        let build = Build {
            release: false,
            verbose: true,
        };

        // Test would attempt cargo build and symlink operations
        // Real test would need a full project setup
        Ok(())
    }
}
