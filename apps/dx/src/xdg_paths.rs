use std::env;
use std::path::PathBuf;

/// XDG directory paths for dx configuration and data
#[derive(Debug)]
pub struct DxPaths {
    pub config_root: PathBuf,
    pub cache_root: PathBuf,
    pub state_root: PathBuf,
}

impl DxPaths {
    /// Initialize XDG paths using the xdg crate
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let xdg_dirs = xdg::BaseDirectories::new()?;

        Ok(Self {
            config_root: xdg_dirs.create_config_directory("dx")?,
            cache_root: xdg_dirs.create_cache_directory("dx")?,
            state_root: xdg_dirs.create_state_directory("dx")?,
        })
    }

    /// Get configuration directory for an extension
    pub fn config_ext_dir(&self, ext: &str) -> PathBuf {
        self.config_root.join("ext").join(ext)
    }

    /// Get repo-local extension directory (relative to current working dir)
    pub fn repo_local_ext_dir(&self, ext: &str) -> PathBuf {
        env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(".dx")
            .join("ext")
            .join(ext)
    }

    /// Get bin directory for dx shims and tools  
    /// Uses ~/.dx/bin for compatibility with bootstrap scripts
    pub fn bin_root(&self) -> PathBuf {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("~"))
            .join(".dx")
            .join("bin")
    }

    /// Get path to startup.toml configuration file
    pub fn startup_toml(&self) -> PathBuf {
        self.config_root.join("startup.toml")
    }

    /// Get managed ZDOTDIR root directory
    pub fn zdotdir_root(&self) -> PathBuf {
        self.config_root.join("zdotdir")
    }

    /// Get path to specific managed file in ZDOTDIR
    pub fn zdotdir_file(&self, name: &str) -> PathBuf {
        self.zdotdir_root().join(name)
    }

    /// Get path to $HOME/.zshenv (bootstrap file)
    pub fn home_zshenv(&self) -> PathBuf {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("~"))
            .join(".zshenv")
    }

    /// Get config home directory (alias for config_root for compatibility)
    pub fn config_home(&self) -> &PathBuf {
        &self.config_root
    }

    /// Get router index directory
    pub fn router_index_dir(&self) -> PathBuf {
        self.state_root.join("router")
    }

    /// Get path to router index file
    pub fn router_index_path(&self) -> PathBuf {
        self.router_index_dir().join("index.json")
    }
}

/// Helper for extension directory paths
pub struct ExtensionDir {
    pub base: PathBuf,
}

impl ExtensionDir {
    pub fn new(base: PathBuf) -> Self {
        Self { base }
    }

    /// Get the bin subdirectory for direct command executables
    pub fn bin_dir(&self) -> PathBuf {
        self.base.join("bin")
    }

    /// Get path to a specific command executable in bin/
    pub fn bin_command(&self, cmd: &str) -> PathBuf {
        self.bin_dir().join(cmd)
    }

    /// Get path to the dx-ext router script
    pub fn router_path(&self) -> PathBuf {
        self.base.join("dx-ext")
    }

    /// Get path to the manifest file
    pub fn manifest_path(&self) -> PathBuf {
        self.base.join("manifest")
    }

    /// Check if this extension directory exists
    pub fn exists(&self) -> bool {
        self.base.exists() && self.base.is_dir()
    }
}

/// Path utility functions

/// Expand tilde (~) to home directory
pub fn expand_tilde(path: &str) -> String {
    if path.starts_with('~') {
        if let Some(home) = dirs::home_dir() {
            path.replacen('~', &home.display().to_string(), 1)
        } else {
            path.to_string()
        }
    } else {
        path.to_string()
    }
}

/// Join path components into a colon-separated PATH string
pub fn join_path(paths: Vec<String>) -> String {
    paths.join(":")
}

/// Check if running on macOS
pub fn is_macos() -> bool {
    cfg!(target_os = "macos")
}
