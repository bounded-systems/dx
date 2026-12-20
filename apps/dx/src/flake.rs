use crate::errors::{DxError, Result};
use crate::nix::{NixCmd, NixCmdConfig};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Manager for flake-related operations
pub struct FlakeManager;

impl FlakeManager {
    /// Generate flake.lock using container runtime
    pub fn generate_lock(path: &Path) -> Result<()> {
        // Try podman first, then fall back to docker
        if let Ok(true) = Self::has_podman() {
            Self::generate_lock_podman(path)
        } else if let Ok(true) = Self::has_docker() {
            Self::generate_lock_docker(path)
        } else {
            Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "No container runtime available (need podman or docker)",
            ))
        }
    }

    /// Track flake.lock in git with temporary identity
    pub fn track_lock(path: &Path) -> Result<()> {
        // Temporary git config for commit
        let config = [("user.name", "dx"), ("user.email", "dx@example")];

        // Add and commit flake.lock
        for (key, value) in &config {
            Self::git_config_temp(path, key, value)?;
        }

        Self::git_add(path, "flake.lock")?;
        Self::git_commit(path, "chore(nix): track flake.lock")?;

        Ok(())
    }

    /// Check if podman is available
    fn has_podman() -> Result<bool> {
        let output = Command::new("podman").arg("--version").output();

        Ok(output.is_ok())
    }

    /// Check if docker is available
    fn has_docker() -> Result<bool> {
        let output = Command::new("docker").arg("--version").output();

        Ok(output.is_ok())
    }

    /// Generate flake.lock using podman
    fn generate_lock_podman(path: &Path) -> Result<()> {
        let status = Command::new("podman")
            .arg("run")
            .arg("--rm")
            .arg("-v")
            .arg(format!("{}:/work", path.display()))
            .arg("-w")
            .arg("/work")
            .arg("nixos/nix")
            .arg("nix")
            .arg("--extra-experimental-features")
            .arg("nix-command flakes")
            .arg("flake")
            .arg("lock")
            .status()
            .map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed to run podman: {}", e),
                )
            })?;

        if !status.success() {
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "Failed to generate flake.lock with podman",
            ));
        }

        Ok(())
    }

    /// Generate flake.lock using docker
    fn generate_lock_docker(path: &Path) -> Result<()> {
        let status = Command::new("docker")
            .arg("run")
            .arg("--rm")
            .arg("-v")
            .arg(format!("{}:/work", path.display()))
            .arg("-w")
            .arg("/work")
            .arg("nixos/nix")
            .arg("nix")
            .arg("--extra-experimental-features")
            .arg("nix-command flakes")
            .arg("flake")
            .arg("lock")
            .status()
            .map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed to run docker: {}", e),
                )
            })?;

        if !status.success() {
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "Failed to generate flake.lock with docker",
            ));
        }

        Ok(())
    }

    /// Set temporary git config value
    fn git_config_temp(path: &Path, key: &str, value: &str) -> Result<()> {
        let status = Command::new("git")
            .arg("-c")
            .arg(format!("{}={}", key, value))
            .arg("config")
            .arg("--local")
            .arg(key)
            .arg(value)
            .current_dir(path)
            .status()
            .map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed to set git config: {}", e),
                )
            })?;

        if !status.success() {
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed to set git config {}", key),
            ));
        }

        Ok(())
    }

    /// Add file to git
    fn git_add(path: &Path, file: &str) -> Result<()> {
        let status = Command::new("git")
            .arg("add")
            .arg(file)
            .current_dir(path)
            .status()
            .map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed to run git add: {}", e),
                )
            })?;

        if !status.success() {
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed to add {} to git", file),
            ));
        }

        Ok(())
    }

    /// Create git commit with message
    fn git_commit(path: &Path, message: &str) -> Result<()> {
        let status = Command::new("git")
            .arg("-c")
            .arg("user.name=dx")
            .arg("-c")
            .arg("user.email=dx@example")
            .arg("commit")
            .arg("-m")
            .arg(message)
            .current_dir(path)
            .status()
            .map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed to run git commit: {}", e),
                )
            })?;

        if !status.success() {
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "Failed to create git commit",
            ));
        }

        Ok(())
    }
}

/// Available flake commands
#[derive(clap::Subcommand, Debug)]
pub enum FlakeCommand {
    /// Generate and track flake.lock
    Lock {
        /// Allow lock file writes
        #[arg(long)]
        commit_lock_file: bool,

        /// Force lock file refresh
        #[arg(long)]
        refresh: bool,
    },
}

/// Commands for flake management
pub struct FlakeCommands;

impl FlakeCommands {
    /// Handle dx flake lock command
    pub fn handle_lock(commit_lock_file: bool, refresh: bool) -> Result<()> {
        let current_dir = std::env::current_dir()?;

        // Create Nix command configuration
        let config = NixCmdConfig {
            allow_lock_writes: commit_lock_file || refresh,
            quiet: false, // We want to see lock file generation progress
        };

        // Build the nix flake lock command
        let mut cmd = NixCmd::with_config(config).arg("flake").arg("lock");

        if refresh {
            cmd = cmd.arg("--refresh");
        }

        println!(
            "🔒 Generating flake.lock{}...",
            if refresh { " (with refresh)" } else { "" }
        );

        // Run the command
        let result = cmd.run()?;
        if !result.success {
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "Failed to generate flake.lock",
            ));
        }

        // Track in git if we're in a repo and commit_lock_file is true
        if commit_lock_file {
            if let Ok(true) = Self::is_in_git_repo(&current_dir) {
                println!("📝 Tracking flake.lock in git...");
                FlakeManager::track_lock(&current_dir)?;
            }
        }

        println!("✅ flake.lock generated successfully");
        Ok(())
    }

    /// Check if path is in a git repository
    fn is_in_git_repo(path: &Path) -> Result<bool> {
        let output = Command::new("git")
            .arg("rev-parse")
            .arg("--is-inside-work-tree")
            .current_dir(path)
            .output()
            .map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed to check git repo: {}", e),
                )
            })?;

        Ok(output.status.success())
    }
}
