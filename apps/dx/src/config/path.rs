use crate::config::Config;
use crate::errors::{DxError, DxErrorCode, Result};
use crate::xdg_paths::DxPaths;
use anyhow::Context;
use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};

/// Path management guard for ultra-strict mode
pub struct PathGuard {
    dx_paths: DxPaths,
    allowed_paths: HashSet<PathBuf>,
    original_path: Option<String>,
}

impl PathGuard {
    /// Create new path guard using configuration
    pub fn new(config: &Config) -> anyhow::Result<Self> {
        let dx_paths =
            DxPaths::new().map_err(|e| DxError::new(DxErrorCode::DXE1001, e.to_string()))?;
        let bin_root = dx_paths.bin_root();

        let mut guard = Self {
            dx_paths,
            allowed_paths: HashSet::new(),
            original_path: env::var("PATH").ok(),
        };

        // Initialize allowed paths
        guard.reset_allowed_paths();

        // Apply configuration
        if config.path.guard_disabled {
            // Leave allowed_paths as reset; apply() will be a no-op
        } else if config.path.guard_enabled && config.path.guard_ultra_strict {
            // Ultra-strict mode: only ~/.dx/bin and /bin
            guard.allowed_paths.clear();
            guard.allowed_paths.insert(bin_root);
            guard.allowed_paths.insert(PathBuf::from("/bin"));
        }

        Ok(guard)
    }

    /// Reset allowed paths to default
    pub fn reset_allowed_paths(&mut self) {
        self.allowed_paths.clear();

        // Standard system paths
        for path in ["/bin", "/usr/bin", "/usr/local/bin"] {
            self.allowed_paths.insert(PathBuf::from(path));
        }

        // DX bin directory
        self.allowed_paths.insert(self.dx_paths.bin_root());
    }

    /// Allow additional path
    pub fn allow_path<P: AsRef<Path>>(&mut self, path: P) {
        self.allowed_paths.insert(path.as_ref().to_path_buf());
    }

    /// Check if path is allowed
    pub fn is_path_allowed<P: AsRef<Path>>(&self, path: P) -> bool {
        self.allowed_paths.contains(path.as_ref())
    }

    /// Apply path restrictions to current environment
    pub fn apply(&self) -> Result<()> {
        // If disabled by config or env, do nothing
        if std::env::var("DX_PATH_DISABLED")
            .map(|v| {
                v == "1"
                    || v.eq_ignore_ascii_case("true")
                    || v.eq_ignore_ascii_case("yes")
                    || v.eq_ignore_ascii_case("on")
            })
            .unwrap_or(false)
        {
            return Ok(());
        }
        // Build new PATH from allowed paths
        let new_path = self
            .allowed_paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(":");

        // Set new PATH
        env::set_var("PATH", &new_path);
        env::set_var("DX_ALLOWED_PATHS", &new_path);
        env::set_var("DX_PATH_GUARDED", "1");

        Ok(())
    }

    /// Check current PATH for unauthorized entries
    pub fn check_current_path(&self) -> Vec<PathBuf> {
        let current_path = env::var("PATH").unwrap_or_default();
        current_path
            .split(':')
            .map(PathBuf::from)
            .filter(|p| !self.is_path_allowed(p))
            .collect()
    }

    /// Find allowed path containing a tool
    pub fn find_tool(&self, tool: &str) -> Option<PathBuf> {
        for path in &self.allowed_paths {
            let tool_path = path.join(tool);
            if tool_path.exists() {
                return Some(tool_path);
            }
        }
        None
    }

    /// Generate cleanup script for shell
    pub fn generate_cleanup_script(&self, shell: &str) -> String {
        let new_path = self
            .allowed_paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(":");

        match shell {
            "bash" | "zsh" => format!(
                "export PATH=\"{}\";\nexport DX_ALLOWED_PATHS=\"{}\";\nexport DX_PATH_GUARDED=1;\n",
                new_path, new_path
            ),
            "fish" => format!(
                "set -gx PATH {};\nset -gx DX_ALLOWED_PATHS {};\nset -gx DX_PATH_GUARDED 1;\n",
                new_path, new_path
            ),
            _ => format!(
                "# Unsupported shell: {}\n# Manually set PATH={}\n",
                shell, new_path
            ),
        }
    }

    /// Get suggestion for missing tool
    pub fn suggest_for_missing_tool(&self, tool: &str) -> String {
        // Try to find tool in standard locations
        let standard_paths = [
            "/usr/bin",
            "/usr/local/bin",
            "/opt/homebrew/bin", // Common on macOS
            "/snap/bin",         // Common on Linux
        ];

        for path in standard_paths {
            let tool_path = Path::new(path).join(tool);
            if tool_path.exists() {
                return format!(
                    "Tool '{}' found in {} but blocked by path guard.\n\
                     Use 'dx run tool {}' to execute it, or\n\
                     Add {} to DX_ALLOWED_PATHS to allow direct access.",
                    tool, path, tool, path
                );
            }
        }

        // Tool not found in standard locations
        format!(
            "Tool '{}' not found in standard locations.\n\
             Use 'dx install {}' to install via dx package management.",
            tool, tool
        )
    }

    /// Check if ultra-strict mode is safe in current environment
    pub fn check_ultra_strict_safety(&self) -> Vec<String> {
        let mut warnings = Vec::new();

        // Check for essential development tools
        let essential_tools = [
            ("git", "version control"),
            ("cargo", "Rust package manager"),
            ("npm", "Node.js package manager"),
            ("python", "Python interpreter"),
        ];

        for (tool, purpose) in essential_tools {
            if self.find_tool(tool).is_none() {
                warnings.push(format!(
                    "{} ({}) not available in ultra-strict mode",
                    tool, purpose
                ));
            }
        }

        // Check for active development shells
        if env::var("IN_NIX_SHELL").is_ok() || env::var("DEVSHELL").is_ok() {
            warnings.push("Ultra-strict mode may interfere with active development shell".into());
        }

        // Check common CI environment variables
        if env::var("CI").is_ok() || env::var("GITHUB_ACTIONS").is_ok() {
            warnings.push("Ultra-strict mode not recommended in CI environment".into());
        }

        warnings
    }
}

impl Drop for PathGuard {
    fn drop(&mut self) {
        // Restore original PATH if it was modified
        if let Some(original) = &self.original_path {
            env::set_var("PATH", original);
            env::remove_var("DX_PATH_GUARDED");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn setup_test_env() -> (TempDir, Config) {
        let temp = TempDir::new().unwrap();
        std::fs::create_dir_all(temp.path().join("bin")).unwrap();

        let mut config = Config::default();
        config.path.guard_enabled = true;
        config.path.guard_ultra_strict = true;

        (temp, config)
    }

    #[test]
    fn test_path_guard_creation() {
        let (_temp, config) = setup_test_env();
        let guard = PathGuard::new(&config).unwrap();

        // Should only have /bin and ~/.dx/bin in ultra-strict mode
        assert_eq!(guard.allowed_paths.len(), 2);
        assert!(guard.is_path_allowed("/bin"));
        assert!(guard.is_path_allowed(&DxPaths::new().unwrap().bin_root()));
    }

    #[test]
    fn test_path_modification() {
        let (_temp, config) = setup_test_env();
        let guard = PathGuard::new(&config).unwrap();

        // Save original PATH
        let original_path = env::var("PATH").unwrap_or_default();

        // Apply restrictions
        guard.apply().unwrap();

        // Check PATH was modified
        let new_path = env::var("PATH").unwrap();
        assert_ne!(new_path, original_path);
        assert!(env::var("DX_PATH_GUARDED").is_ok());

        // Check PATH format
        assert!(new_path.contains("/bin"));
        assert!(new_path.contains(".dx/bin"));
    }

    #[test]
    fn test_tool_finding() {
        let (temp, config) = setup_test_env();
        let guard = PathGuard::new(&config).unwrap();

        // Create fake tool in temp bin
        let bin_path = temp.path().join("bin");
        let tool_path = bin_path.join("test-tool");
        std::fs::write(&tool_path, "").unwrap();

        // Allow temp bin
        let mut guard = guard;
        guard.allow_path(&bin_path);

        // Should find tool
        assert!(guard.find_tool("test-tool").is_some());
        assert!(guard.find_tool("nonexistent").is_none());
    }

    #[test]
    fn test_shell_script_generation() {
        let (_temp, config) = setup_test_env();
        let guard = PathGuard::new(&config).unwrap();

        // Test bash/zsh script
        let bash_script = guard.generate_cleanup_script("bash");
        assert!(bash_script.contains("export PATH="));
        assert!(bash_script.contains("export DX_PATH_GUARDED=1"));

        // Test fish script
        let fish_script = guard.generate_cleanup_script("fish");
        assert!(fish_script.contains("set -gx PATH"));
        assert!(fish_script.contains("set -gx DX_PATH_GUARDED 1"));
    }

    #[test]
    fn test_missing_tool_suggestions() {
        let (_temp, config) = setup_test_env();
        let guard = PathGuard::new(&config).unwrap();

        let suggestion = guard.suggest_for_missing_tool("nonexistent-tool");
        assert!(suggestion.contains("dx install"));

        // Test with existing tool (assuming git exists in /usr/bin)
        let git_suggestion = guard.suggest_for_missing_tool("git");
        assert!(
            git_suggestion.contains("dx run tool git") || git_suggestion.contains("dx install git")
        );
    }

    #[test]
    fn test_ultra_strict_safety_check() {
        let (_temp, config) = setup_test_env();
        let guard = PathGuard::new(&config).unwrap();

        // Set some test environment variables
        env::set_var("IN_NIX_SHELL", "1");

        let warnings = guard.check_ultra_strict_safety();
        assert!(!warnings.is_empty());
        assert!(warnings.iter().any(|w| w.contains("development shell")));

        // Clean up
        env::remove_var("IN_NIX_SHELL");
    }
}
