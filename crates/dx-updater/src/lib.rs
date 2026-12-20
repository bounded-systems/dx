//! dx-updater: Self-update functionality for the dx CLI
//!
//! This crate provides the core logic for checking and applying updates to the dx binary,
//! including symlink-based installation with Nix GC roots and rollback support.

pub mod error;
pub mod flake;
pub mod install;
pub mod metadata;
pub mod nix_build;
pub mod sarif;

pub use error::{Result, UpdateError};
pub use flake::{find_flake_root, FlakeInfo};
pub use install::{install_candidate, rollback, InstallOutcome, InstallPolicy};
pub use metadata::{DxInstallMeta, DxVersionInfo, UpdateStatus};
pub use nix_build::{build_flake_dx, BuildFlags, BuildResult};
pub use sarif::{write_sarif, SarifReport};

use std::path::PathBuf;

/// Main updater context that coordinates all operations
pub struct DxUpdater {
    flake_path: PathBuf,
    install_dir: PathBuf,
    metadata_path: PathBuf,
    lock_path: PathBuf,
}

impl DxUpdater {
    /// Create a new updater instance with default paths
    pub fn new(flake_path: Option<PathBuf>) -> Result<Self> {
        let flake_path = match flake_path {
            Some(path) => path,
            None => find_flake_root(None)?,
        };

        let home_dir = home::home_dir().ok_or(UpdateError::HomeDir)?;
        let install_dir = home_dir.join(".local/share/dx");
        let metadata_path = install_dir.join("metadata.json");
        let lock_path = install_dir.join("lock");

        // Ensure install directory exists
        std::fs::create_dir_all(&install_dir)?;

        Ok(Self {
            flake_path,
            install_dir,
            metadata_path,
            lock_path,
        })
    }

    /// Check if an update is available
    pub fn check_upgrades(&self, flags: &BuildFlags) -> Result<UpdateStatus> {
        let _lock = self.acquire_lock()?;

        let current = self.current_installed_metadata()?;
        let candidate = build_flake_dx(&self.flake_path, flags)?;

        Ok(metadata::compare(&current, &candidate.version_info))
    }

    /// Apply an available update
    pub fn self_update(
        &self,
        flags: &BuildFlags,
        policy: &InstallPolicy,
    ) -> Result<InstallOutcome> {
        let _lock = self.acquire_lock()?;

        let candidate = build_flake_dx(&self.flake_path, flags)?;
        install_candidate(&candidate, policy, &self.install_dir)
    }

    /// Get current installed metadata
    pub fn current_installed_metadata(&self) -> Result<DxInstallMeta> {
        metadata::current_installed_metadata(&self.metadata_path)
    }

    /// Rollback to previous version
    pub fn rollback(&self) -> Result<InstallOutcome> {
        let _lock = self.acquire_lock()?;
        rollback(&self.install_dir)
    }

    /// Acquire an exclusive lock to prevent concurrent operations
    fn acquire_lock(&self) -> Result<std::fs::File> {
        use fs2::FileExt;
        use std::fs::OpenOptions;

        let lock_file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&self.lock_path)?;

        lock_file
            .try_lock_exclusive()
            .map_err(|_| UpdateError::ConcurrentOperation)?;

        Ok(lock_file)
    }
}
