use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, env, fs, path::Path};

#[cfg(feature = "schemars")]
use schemars::JsonSchema;

/// Main configuration schema for dx routing and auditing
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[cfg_attr(feature = "schemars", derive(JsonSchema))]
pub struct DxConfig {
    /// Global enable/disable state
    #[serde(default)]
    pub disabled: bool,

    /// Command routing configuration
    #[serde(default)]
    pub routing: RoutingConfig,

    /// Path auditing and purity enforcement
    #[serde(default)]
    pub audit: AuditConfig,

    /// Cache behavior and backends
    #[serde(default)]
    pub cache: CacheConfig,

    /// Development shell integration
    #[serde(default)]
    pub devshell: DevshellConfig,

    /// Store path pins for critical tools
    #[serde(default)]
    pub pins: PinsConfig,
}

/// Routing configuration
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schemars", derive(JsonSchema))]
pub struct RoutingConfig {
    /// Enable command routing via command_not_found handlers
    #[serde(default)]
    pub enabled: bool,

    /// Minimal PATH baseline when routing is enabled
    #[serde(default = "default_path_baseline")]
    pub path_baseline: String,

    /// Preserve existing command_not_found handlers (chain-safe)
    #[serde(default = "default_true")]
    pub chain_safe: bool,

    /// Prefer /nix/store paths over host system tools
    #[serde(default = "default_true")]
    pub prefer_store: bool,

    /// Fallback to existing shims when routing fails
    #[serde(default = "default_true")]
    pub fallback_shims: bool,
}

/// Enhanced audit configuration with proper macOS system directory handling
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schemars", derive(JsonSchema))]
pub struct AuditConfig {
    /// Enable path auditing and enforcement
    #[serde(default = "default_true")]
    pub enabled: bool,

    /// System baseline directories (always allowed, no warnings)
    #[serde(default = "default_baseline_dirs")]
    pub baseline_dirs: Vec<String>,

    /// Migratable directories (warn but allow - prefer Nix equivalents)
    #[serde(default = "default_migratable_dirs")]
    pub migratable_dirs: Vec<String>,

    /// Polluting directories (warn or deny - untracked host changes)
    #[serde(default = "default_polluting_dirs")]
    pub polluting_dirs: Vec<String>,

    /// Individual tool overrides (allow/warn/deny specific tools)
    #[serde(default)]
    pub tool_overrides: HashMap<String, AuditAction>,

    /// How to handle polluting directory violations
    #[serde(default = "default_deny_mode")]
    pub deny_mode: DenyMode,

    /// Only warn/deny once per shell session
    #[serde(default = "default_true")]
    pub once_per_session: bool,
}

/// Cache configuration
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schemars", derive(JsonSchema))]
pub struct CacheConfig {
    /// Cache backend: "filemap" or "sqlite"
    #[serde(default = "default_cache_backend")]
    pub backend: String,

    /// TTL in seconds (0 = no TTL, use change detection)
    #[serde(default)]
    pub ttl_seconds: u64,

    /// Prefetch missing tools automatically
    #[serde(default = "default_true")]
    pub prefetch_on_miss: bool,
}

/// Development shell configuration
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schemars", derive(JsonSchema))]
pub struct DevshellConfig {
    /// Project-specific command map files to search for
    #[serde(default = "default_project_map_files")]
    pub project_map_files: Vec<String>,
}

/// Store path pins for critical tools
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[cfg_attr(feature = "schemars", derive(JsonSchema))]
pub struct PinsConfig {
    /// Pinned nix binary (absolute store path)
    pub nix: Option<String>,
    /// Other critical tools to pin
    #[serde(flatten)]
    pub other: std::collections::HashMap<String, String>,
}

/// Audit actions for path violations
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schemars", derive(JsonSchema))]
pub enum AuditAction {
    /// Allow without any warnings
    #[serde(rename = "allow")]
    Allow,
    /// Show warning but allow execution
    #[serde(rename = "warn")]
    Warn,
    /// Block execution with error message
    #[serde(rename = "deny")]
    Deny,
}

/// Deny mode for polluting directories
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schemars", derive(JsonSchema))]
pub enum DenyMode {
    /// Show warning but allow execution
    #[serde(rename = "warn")]
    Warn,
    /// Block execution completely
    #[serde(rename = "hard")]
    Hard,
}

impl Default for RoutingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            path_baseline: default_path_baseline(),
            chain_safe: true,
            prefer_store: true,
            fallback_shims: true,
        }
    }
}

impl Default for AuditConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            baseline_dirs: default_baseline_dirs(),
            migratable_dirs: default_migratable_dirs(),
            polluting_dirs: default_polluting_dirs(),
            tool_overrides: HashMap::new(),
            deny_mode: default_deny_mode(),
            once_per_session: true,
        }
    }
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            backend: default_cache_backend(),
            ttl_seconds: 0,
            prefetch_on_miss: true,
        }
    }
}

impl Default for DevshellConfig {
    fn default() -> Self {
        Self {
            project_map_files: default_project_map_files(),
        }
    }
}

// Default value functions
fn default_true() -> bool {
    true
}

fn default_path_baseline() -> String {
    if cfg!(target_os = "macos") {
        "~/.config/dx/bin:/bin:/sbin".to_string()
    } else {
        "~/.config/dx/bin:/bin".to_string()
    }
}

/// System baseline directories - always allowed, no warnings
/// These are provided by the OS and shouldn't be replaced
fn default_baseline_dirs() -> Vec<String> {
    if cfg!(target_os = "macos") {
        vec![
            "/bin".to_string(),  // Core POSIX utilities
            "/sbin".to_string(), // System admin tools (mount, ifconfig, etc.)
        ]
    } else {
        vec![
            "/bin".to_string(),
            "/sbin".to_string(),
            "/usr/bin".to_string(),
        ]
    }
}

/// Migratable directories - warn but allow, prefer Nix equivalents
/// These contain tools that could/should be replaced with Nix versions
fn default_migratable_dirs() -> Vec<String> {
    if cfg!(target_os = "macos") {
        vec![
            "/usr/bin".to_string(), // Extended system utilities - MOVED FROM BASELINE for PATH gating
            "/usr/sbin".to_string(), // System admin tools that could be from Nix
        ]
    } else {
        vec![
            "/usr/sbin".to_string(),
            "/usr/local/bin".to_string(), // On Linux, this might be more acceptable
        ]
    }
}

/// Polluting directories - warn or deny, these represent untracked changes
/// These directories contain software installed outside package management
fn default_polluting_dirs() -> Vec<String> {
    if cfg!(target_os = "macos") {
        vec![
            "/usr/local/bin".to_string(),     // Homebrew, Docker Desktop
            "/usr/local/sbin".to_string(),    // Homebrew system tools
            "/opt/homebrew/bin".to_string(),  // Apple Silicon Homebrew
            "/opt/homebrew/sbin".to_string(), // Apple Silicon Homebrew system
            "/opt/local/bin".to_string(),     // MacPorts
            "/opt/local/sbin".to_string(),    // MacPorts system tools
        ]
    } else {
        vec![
            "/usr/local/bin".to_string(),
            "/usr/local/sbin".to_string(),
            "/opt".to_string(), // Various third-party installs
        ]
    }
}

fn default_deny_mode() -> DenyMode {
    DenyMode::Hard
}

fn default_cache_backend() -> String {
    "filemap".to_string()
}

fn default_project_map_files() -> Vec<String> {
    vec![
        "./.dx/router.map.json".to_string(),
        "./.devenv/router.map.json".to_string(),
    ]
}

/// Configuration loader with precedence handling
pub struct ConfigLoader {
    xdg_dirs: xdg::BaseDirectories,
}

impl ConfigLoader {
    pub fn new() -> Result<Self> {
        let xdg_dirs = xdg::BaseDirectories::with_prefix("dx")
            .context("Failed to initialize XDG directories")?;

        Ok(Self { xdg_dirs })
    }

    /// Load configuration with precedence: project -> user -> defaults -> env overrides
    pub fn load(&self) -> Result<DxConfig> {
        let mut config = DxConfig::default();

        // 1. Load user config if it exists
        if let Some(user_path) = self.xdg_dirs.find_config_file("startup.toml") {
            let user_config = self.load_from_file(&user_path).with_context(|| {
                format!("Failed to load user config from {}", user_path.display())
            })?;
            config = self.merge_config(config, user_config);
        }

        // 2. Load project config if it exists (higher precedence)
        if let Ok(current_dir) = env::current_dir() {
            let project_path = current_dir.join(".dx/startup.toml");
            if project_path.exists() {
                let project_config = self.load_from_file(&project_path).with_context(|| {
                    format!(
                        "Failed to load project config from {}",
                        project_path.display()
                    )
                })?;
                config = self.merge_config(config, project_config);
            }
        }

        // 3. Apply environment variable overrides (highest precedence)
        self.apply_env_overrides(&mut config);

        // 4. Expand and validate paths
        self.expand_paths(&mut config)?;

        Ok(config)
    }

    fn load_from_file(&self, path: &Path) -> Result<DxConfig> {
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to read config file {}", path.display()))?;

        let config: DxConfig = toml::from_str(&content)
            .with_context(|| format!("Failed to parse TOML config from {}", path.display()))?;

        Ok(config)
    }

    fn merge_config(&self, mut base: DxConfig, overlay: DxConfig) -> DxConfig {
        // Simple field-by-field merge (could be more sophisticated)
        base.routing = overlay.routing;
        base.audit = overlay.audit;
        base.cache = overlay.cache;
        base.devshell = overlay.devshell;
        base
    }

    fn apply_env_overrides(&self, config: &mut DxConfig) {
        // Routing overrides
        if let Ok(enabled) = env::var("DX_ROUTING") {
            config.routing.enabled = enabled.to_lowercase() == "true"
                || enabled == "1"
                || enabled.to_lowercase() == "on";
        }

        if let Ok(baseline) = env::var("DX_PATH_BASELINE") {
            config.routing.path_baseline = baseline;
        }

        if let Ok(chain_safe) = env::var("DX_CHAIN_SAFE") {
            config.routing.chain_safe = chain_safe.to_lowercase() == "true" || chain_safe == "1";
        }

        // Audit overrides
        if let Ok(enabled) = env::var("DX_AUDIT") {
            config.audit.enabled = enabled.to_lowercase() == "true"
                || enabled == "1"
                || enabled.to_lowercase() == "on";
        }

        if let Ok(paths) = env::var("DX_WARN_PATHS") {
            config.audit.migratable_dirs = paths.split(':').map(|s| s.to_string()).collect();
        }

        if let Ok(paths) = env::var("DX_DENY_PATHS") {
            config.audit.polluting_dirs = paths.split(':').map(|s| s.to_string()).collect();
        }
    }

    fn expand_paths(&self, config: &mut DxConfig) -> Result<()> {
        // Expand ~ and environment variables in paths
        config.routing.path_baseline = self.expand_path(&config.routing.path_baseline)?;

        config.audit.baseline_dirs = config
            .audit
            .baseline_dirs
            .iter()
            .map(|p| self.expand_path(p))
            .collect::<Result<Vec<_>>>()?;

        config.audit.migratable_dirs = config
            .audit
            .migratable_dirs
            .iter()
            .map(|p| self.expand_path(p))
            .collect::<Result<Vec<_>>>()?;

        config.audit.polluting_dirs = config
            .audit
            .polluting_dirs
            .iter()
            .map(|p| self.expand_path(p))
            .collect::<Result<Vec<_>>>()?;

        Ok(())
    }

    fn expand_path(&self, path: &str) -> Result<String> {
        if path.starts_with('~') {
            if let Some(home) = dirs::home_dir() {
                Ok(path.replacen('~', &home.to_string_lossy(), 1))
            } else {
                Ok(path.to_string())
            }
        } else {
            // Could also expand env vars here if needed
            Ok(path.to_string())
        }
    }
}

/// Audit evaluation logic
impl AuditConfig {
    /// Determine the audit action for a given executable path
    pub fn evaluate_path(&self, exe_path: &Path) -> AuditAction {
        let path_str = exe_path.to_string_lossy();

        // Check tool-specific overrides first
        if let Some(tool_name) = exe_path.file_name().and_then(|n| n.to_str()) {
            if let Some(&action) = self.tool_overrides.get(tool_name) {
                return action;
            }
        }

        // Check directory-based rules
        for baseline_dir in &self.baseline_dirs {
            if path_str.starts_with(baseline_dir) {
                return AuditAction::Allow;
            }
        }

        for migratable_dir in &self.migratable_dirs {
            if path_str.starts_with(migratable_dir) {
                return AuditAction::Warn;
            }
        }

        for polluting_dir in &self.polluting_dirs {
            if path_str.starts_with(polluting_dir) {
                return match self.deny_mode {
                    DenyMode::Warn => AuditAction::Warn,
                    DenyMode::Hard => AuditAction::Deny,
                };
            }
        }

        // Default: allow (for paths not matching any rules)
        AuditAction::Allow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config_macos() {
        let config = DxConfig::default();

        // On macOS, PATH baseline should exclude /usr/bin (gated for determinism)
        if cfg!(target_os = "macos") {
            assert!(!config.routing.path_baseline.contains("/usr/bin"));
            assert!(config.routing.path_baseline.contains("/bin"));
            assert!(config.routing.path_baseline.contains("/sbin"));
            assert!(config.routing.path_baseline.contains("~/.config/dx/bin"));

            // /usr/bin should be in migratable (warn but allow)
            assert!(!config.audit.baseline_dirs.contains(&"/usr/bin".to_string()));
            assert!(config
                .audit
                .migratable_dirs
                .contains(&"/usr/bin".to_string()));
            assert!(config.audit.baseline_dirs.contains(&"/sbin".to_string()));

            // Homebrew should still be in polluting dirs
            assert!(config
                .audit
                .polluting_dirs
                .contains(&"/usr/local/bin".to_string()));
            assert!(config
                .audit
                .polluting_dirs
                .contains(&"/opt/homebrew/bin".to_string()));
        }
    }

    #[test]
    fn test_audit_evaluation() {
        let config = AuditConfig::default();

        // System baseline should be allowed
        assert_eq!(
            config.evaluate_path(Path::new("/bin/sh")),
            AuditAction::Allow
        );
        assert_eq!(
            config.evaluate_path(Path::new("/sbin/mount")),
            AuditAction::Allow
        );

        if cfg!(target_os = "macos") {
            // /usr/bin is now migratable, so should warn
            assert_eq!(
                config.evaluate_path(Path::new("/usr/bin/env")),
                AuditAction::Warn
            );

            // Homebrew should be denied (with default hard mode)
            assert_eq!(
                config.evaluate_path(Path::new("/usr/local/bin/brew")),
                AuditAction::Deny
            );
            assert_eq!(
                config.evaluate_path(Path::new("/opt/homebrew/bin/git")),
                AuditAction::Deny
            );
        }
    }

    #[test]
    fn test_tool_overrides() {
        let mut config = AuditConfig::default();
        config
            .tool_overrides
            .insert("docker".to_string(), AuditAction::Allow);

        // Even if docker is in a polluting directory, tool override should win
        assert_eq!(
            config.evaluate_path(Path::new("/usr/local/bin/docker")),
            AuditAction::Allow
        );
    }
}
