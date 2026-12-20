use crate::errors::{DxError, DxErrorCode};
use anyhow::{Context, Error as AnyhowError, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
pub mod env;
pub mod features;
pub mod path;
pub mod validate;

pub use env::*;
pub use features::*;
pub use path::*;
pub use validate::*;

use crate::xdg_paths::DxPaths;

/// Core configuration structure containing all dx settings
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub devshell: DevshellConfig,
    #[serde(default)]
    pub path: PathConfig,
    #[serde(default)]
    pub warp: WarpConfig,
}

/// Development shell configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevshellConfig {
    #[serde(default = "default_true")]
    pub auto_activate: bool,
    #[serde(default = "default_true")]
    pub prefer_direnv: bool,
    #[serde(default)]
    pub init: InitConfig,
    #[serde(default)]
    pub mode: ModeConfig,
    #[serde(default)]
    pub nesting: NestingConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitConfig {
    #[serde(default = "default_prompt_ask")]
    pub prompt: String, // "ask" | "always" | "never"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModeConfig {
    #[serde(default = "default_mode_auto")]
    pub default: String, // "auto" | "pure" | "default"
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NestingConfig {
    #[serde(default)]
    pub allow: bool,
}

/// Path guard configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathConfig {
    #[serde(default = "default_true")]
    pub guard_enabled: bool,
    #[serde(default = "default_true")]
    pub guard_ultra_strict: bool,
    #[serde(default)]
    pub guard_disabled: bool,
}

/// Warp terminal integration configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarpConfig {
    #[serde(default = "default_true")]
    pub warpify_enabled: bool,
}

// Default helpers
fn default_true() -> bool {
    true
}
fn default_prompt_ask() -> String {
    "ask".into()
}
fn default_mode_auto() -> String {
    "auto".into()
}

impl Default for DevshellConfig {
    fn default() -> Self {
        Self {
            auto_activate: true,
            prefer_direnv: true,
            init: InitConfig::default(),
            mode: ModeConfig::default(),
            nesting: NestingConfig::default(),
        }
    }
}

impl Default for InitConfig {
    fn default() -> Self {
        Self {
            prompt: default_prompt_ask(),
        }
    }
}

impl Default for ModeConfig {
    fn default() -> Self {
        Self {
            default: default_mode_auto(),
        }
    }
}

impl Default for PathConfig {
    fn default() -> Self {
        Self {
            guard_enabled: true,
            guard_ultra_strict: true,
            guard_disabled: false,
        }
    }
}

impl Default for WarpConfig {
    fn default() -> Self {
        Self {
            warpify_enabled: true,
        }
    }
}

impl Config {
    /// Load configuration from the default location
    pub fn load() -> Result<Self> {
        let dx_paths =
            DxPaths::new().map_err(|e| DxError::new(DxErrorCode::DXE1001, e.to_string()))?;
        let config_path = dx_paths.startup_toml();
        Self::load_from_path(&config_path)
    }

    /// Load configuration from a specific path
    pub fn load_from_path(path: &std::path::Path) -> Result<Self> {
        match fs::read_to_string(path) {
            Ok(content) => toml::from_str(&content)
                .with_context(|| format!("Failed to parse config at {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Return default config if file doesn't exist
                Ok(Config::default())
            }
            Err(e) => {
                Err(e).with_context(|| format!("Failed to read config at {}", path.display()))
            }
        }
    }

    /// Save configuration atomically
    pub fn save(&self) -> Result<()> {
        let dx_paths =
            DxPaths::new().map_err(|e| DxError::new(DxErrorCode::DXE1001, e.to_string()))?;
        let config_path = dx_paths.startup_toml();
        self.save_to_path(&config_path)
    }

    /// Save configuration to a specific path atomically
    pub fn save_to_path(&self, path: &std::path::Path) -> Result<()> {
        // Create parent directory if it doesn't exist
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        // Write to temporary file first
        let tmp_path = path.with_extension("toml.tmp");
        let content = toml::to_string_pretty(self)?;
        fs::write(&tmp_path, content)?;

        // Rename temporary file to target (atomic on most filesystems)
        fs::rename(&tmp_path, path)
            .with_context(|| format!("Failed to save config at {}", path.display()))?;

        Ok(())
    }

    /// Get the effective value for a config key path (e.g. "devshell.auto_activate")
    pub fn get(&self, key: &str) -> Option<toml::Value> {
        let parts: Vec<&str> = key.split('.').collect();
        self.get_nested_value(&parts)
    }

    /// Set a config key path to a specific value
    pub fn set(&mut self, key: &str, value: toml::Value) -> Result<()> {
        let parts: Vec<&str> = key.split('.').collect();
        self.set_nested_value(&parts, value)
            .with_context(|| format!("Failed to set config key: {}", key))
    }

    /// Unset (remove) a config key path, resetting it to the default value
    pub fn unset(&mut self, key: &str) -> Result<()> {
        let parts: Vec<&str> = key.split('.').collect();
        self.unset_nested_value(&parts)
            .with_context(|| format!("Failed to unset config key: {}", key))
    }

    /// Get a nested value using a path of keys
    fn get_nested_value(&self, path: &[&str]) -> Option<toml::Value> {
        match path {
            [] => None,
            [section] => match *section {
                "devshell" => Some(toml::Value::try_from(&self.devshell).ok()?),
                "path" => Some(toml::Value::try_from(&self.path).ok()?),
                "warp" => Some(toml::Value::try_from(&self.warp).ok()?),
                _ => None,
            },
            [section, key, ..] => match *section {
                "devshell" => self.get_devshell_value(&path[1..]),
                "path" => self.get_path_value(&path[1..]),
                "warp" => self.get_warp_value(&path[1..]),
                _ => None,
            },
        }
    }

    /// Set a nested value using a path of keys
    fn set_nested_value(&mut self, path: &[&str], value: toml::Value) -> Result<()> {
        match path {
            [] => Err(anyhow::anyhow!("Empty config key path")),
            [section] => Err(anyhow::anyhow!("Cannot set entire section: {}", section)),
            [section, key, ..] => match *section {
                "devshell" => self.set_devshell_value(&path[1..], value),
                "path" => self.set_path_value(&path[1..], value),
                "warp" => self.set_warp_value(&path[1..], value),
                _ => Err(anyhow::anyhow!("Unknown config section: {}", section)),
            },
        }
    }

    /// Unset a nested value using a path of keys
    fn unset_nested_value(&mut self, path: &[&str]) -> Result<()> {
        match path {
            [] => Err(anyhow::anyhow!("Empty config key path")),
            [section] => match *section {
                "devshell" => {
                    self.devshell = DevshellConfig::default();
                    Ok(())
                }
                "path" => {
                    self.path = PathConfig::default();
                    Ok(())
                }
                "warp" => {
                    self.warp = WarpConfig::default();
                    Ok(())
                }
                _ => Err(anyhow::anyhow!("Unknown config section: {}", section)),
            },
            [section, key, ..] => match *section {
                "devshell" => self.unset_devshell_value(&path[1..]),
                "path" => self.unset_path_value(&path[1..]),
                "warp" => self.unset_warp_value(&path[1..]),
                _ => Err(anyhow::anyhow!("Unknown config section: {}", section)),
            },
        }
    }

    // Helper methods for getting/setting section values
    fn get_devshell_value(&self, path: &[&str]) -> Option<toml::Value> {
        match path {
            ["auto_activate"] => Some(toml::Value::Boolean(self.devshell.auto_activate)),
            ["prefer_direnv"] => Some(toml::Value::Boolean(self.devshell.prefer_direnv)),
            ["init", "prompt"] => Some(toml::Value::String(self.devshell.init.prompt.clone())),
            ["mode", "default"] => Some(toml::Value::String(self.devshell.mode.default.clone())),
            ["nesting", "allow"] => Some(toml::Value::Boolean(self.devshell.nesting.allow)),
            _ => None,
        }
    }

    fn set_devshell_value(&mut self, path: &[&str], value: toml::Value) -> Result<()> {
        match path {
            ["auto_activate"] => {
                self.devshell.auto_activate = value
                    .as_bool()
                    .ok_or_else(|| anyhow::anyhow!("Invalid boolean value"))?;
                Ok(())
            }
            ["prefer_direnv"] => {
                self.devshell.prefer_direnv = value
                    .as_bool()
                    .ok_or_else(|| anyhow::anyhow!("Invalid boolean value"))?;
                Ok(())
            }
            ["init", "prompt"] => {
                let prompt = value
                    .as_str()
                    .ok_or_else(|| anyhow::anyhow!("Invalid string value"))?;
                if !["ask", "always", "never"].contains(&prompt) {
                    return Err(anyhow::anyhow!(
                        "Invalid prompt value: must be 'ask', 'always', or 'never'"
                    ));
                }
                self.devshell.init.prompt = prompt.to_string();
                Ok(())
            }
            ["mode", "default"] => {
                let mode = value
                    .as_str()
                    .ok_or_else(|| anyhow::anyhow!("Invalid string value"))?;
                if !["auto", "pure", "default"].contains(&mode) {
                    return Err(anyhow::anyhow!(
                        "Invalid mode value: must be 'auto', 'pure', or 'default'"
                    ));
                }
                self.devshell.mode.default = mode.to_string();
                Ok(())
            }
            ["nesting", "allow"] => {
                self.devshell.nesting.allow = value
                    .as_bool()
                    .ok_or_else(|| anyhow::anyhow!("Invalid boolean value"))?;
                Ok(())
            }
            _ => Err(anyhow::anyhow!(
                "Unknown devshell config key: {}",
                path.join(".")
            )),
        }
    }

    fn unset_devshell_value(&mut self, path: &[&str]) -> Result<()> {
        match path {
            ["auto_activate"] => {
                self.devshell.auto_activate = DevshellConfig::default().auto_activate;
                Ok(())
            }
            ["prefer_direnv"] => {
                self.devshell.prefer_direnv = DevshellConfig::default().prefer_direnv;
                Ok(())
            }
            ["init", "prompt"] => {
                self.devshell.init.prompt = InitConfig::default().prompt;
                Ok(())
            }
            ["mode", "default"] => {
                self.devshell.mode.default = ModeConfig::default().default;
                Ok(())
            }
            ["nesting", "allow"] => {
                self.devshell.nesting.allow = NestingConfig::default().allow;
                Ok(())
            }
            _ => Err(anyhow::anyhow!(
                "Unknown devshell config key: {}",
                path.join(".")
            )),
        }
    }

    fn get_path_value(&self, path: &[&str]) -> Option<toml::Value> {
        match path {
            ["guard", "enabled"] => Some(toml::Value::Boolean(self.path.guard_enabled)),
            ["guard", "ultra_strict"] => Some(toml::Value::Boolean(self.path.guard_ultra_strict)),
            ["guard", "disabled"] => Some(toml::Value::Boolean(self.path.guard_disabled)),
            _ => None,
        }
    }

    fn set_path_value(&mut self, path: &[&str], value: toml::Value) -> Result<()> {
        match path {
            ["guard", "enabled"] => {
                self.path.guard_enabled = value
                    .as_bool()
                    .ok_or_else(|| anyhow::anyhow!("Invalid boolean value"))?;
                Ok(())
            }
            ["guard", "ultra_strict"] => {
                self.path.guard_ultra_strict = value
                    .as_bool()
                    .ok_or_else(|| anyhow::anyhow!("Invalid boolean value"))?;
                Ok(())
            }
            ["guard", "disabled"] => {
                self.path.guard_disabled = value
                    .as_bool()
                    .ok_or_else(|| anyhow::anyhow!("Invalid boolean value"))?;
                Ok(())
            }
            _ => Err(anyhow::anyhow!(
                "Unknown path config key: {}",
                path.join(".")
            )),
        }
    }

    fn unset_path_value(&mut self, path: &[&str]) -> Result<()> {
        match path {
            ["guard", "enabled"] => {
                self.path.guard_enabled = PathConfig::default().guard_enabled;
                Ok(())
            }
            ["guard", "ultra_strict"] => {
                self.path.guard_ultra_strict = PathConfig::default().guard_ultra_strict;
                Ok(())
            }
            _ => Err(anyhow::anyhow!(
                "Unknown path config key: {}",
                path.join(".")
            )),
        }
    }

    fn get_warp_value(&self, path: &[&str]) -> Option<toml::Value> {
        match path {
            ["warpify", "enabled"] => Some(toml::Value::Boolean(self.warp.warpify_enabled)),
            _ => None,
        }
    }

    fn set_warp_value(&mut self, path: &[&str], value: toml::Value) -> Result<()> {
        match path {
            ["warpify", "enabled"] => {
                self.warp.warpify_enabled = value
                    .as_bool()
                    .ok_or_else(|| anyhow::anyhow!("Invalid boolean value"))?;
                Ok(())
            }
            _ => Err(anyhow::anyhow!(
                "Unknown warp config key: {}",
                path.join(".")
            )),
        }
    }

    fn unset_warp_value(&mut self, path: &[&str]) -> Result<()> {
        match path {
            ["warpify", "enabled"] => {
                self.warp.warpify_enabled = WarpConfig::default().warpify_enabled;
                Ok(())
            }
            _ => Err(anyhow::anyhow!(
                "Unknown warp config key: {}",
                path.join(".")
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn test_default_config() {
        let config = Config::default();
        assert!(config.devshell.auto_activate);
        assert!(config.devshell.prefer_direnv);
        assert_eq!(config.devshell.init.prompt, "ask");
        assert_eq!(config.devshell.mode.default, "auto");
        assert!(!config.devshell.nesting.allow);
        assert!(config.path.guard_enabled);
        assert!(config.path.guard_ultra_strict);
        assert!(config.warp.warpify_enabled);
    }

    #[test]
    fn test_load_nonexistent_config() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("nonexistent.toml");
        let config = Config::load_from_path(&config_path).unwrap();
        assert_eq!(config.devshell.init.prompt, "ask"); // default value
    }

    #[test]
    fn test_save_and_load_config() {
        let mut config = Config::default();
        config.devshell.auto_activate = false;
        config.path.guard_ultra_strict = false;

        let mut temp_file = NamedTempFile::new().unwrap();
        config.save_to_path(temp_file.path()).unwrap();

        let loaded = Config::load_from_path(temp_file.path()).unwrap();
        assert!(!loaded.devshell.auto_activate);
        assert!(!loaded.path.guard_ultra_strict);
    }

    #[test]
    fn test_get_config_value() {
        let config = Config::default();

        // Test valid paths
        assert_eq!(
            config.get("devshell.auto_activate"),
            Some(toml::Value::Boolean(true))
        );
        assert_eq!(
            config.get("devshell.init.prompt"),
            Some(toml::Value::String("ask".into()))
        );
        assert_eq!(
            config.get("path.guard.enabled"),
            Some(toml::Value::Boolean(true))
        );

        // Test invalid paths
        assert_eq!(config.get("invalid.path"), None);
    }

    #[test]
    fn test_set_config_value() {
        let mut config = Config::default();

        // Test valid settings
        config
            .set("devshell.auto_activate", toml::Value::Boolean(false))
            .unwrap();
        assert!(!config.devshell.auto_activate);

        config
            .set("devshell.init.prompt", toml::Value::String("never".into()))
            .unwrap();
        assert_eq!(config.devshell.init.prompt, "never");

        // Test invalid value type
        assert!(config
            .set(
                "devshell.auto_activate",
                toml::Value::String("invalid".into())
            )
            .is_err());

        // Test invalid key path
        assert!(config
            .set("invalid.path", toml::Value::Boolean(true))
            .is_err());
    }

    #[test]
    fn test_unset_config_value() {
        let mut config = Config::default();

        // Modify some values
        config.devshell.auto_activate = false;
        config.path.guard_ultra_strict = false;
        config.devshell.init.prompt = "never".into();

        // Test unsetting individual values
        config.unset("devshell.auto_activate").unwrap();
        assert!(config.devshell.auto_activate); // back to default

        config.unset("path.guard.ultra_strict").unwrap();
        assert!(config.path.guard_ultra_strict); // back to default

        config.unset("devshell.init.prompt").unwrap();
        assert_eq!(config.devshell.init.prompt, "ask"); // back to default

        // Test unsetting entire sections
        config.unset("devshell").unwrap();
        assert_eq!(config.devshell.init.prompt, "ask");
        assert!(config.devshell.auto_activate);
    }
}
