use crate::config::Config;
use anyhow::{Context, Result};
use once_cell::sync::Lazy;
use std::collections::HashMap;

/// A configuration setting to be toggled by a feature
#[derive(Debug, Clone)]
pub struct ConfigSetting {
    pub key: &'static str,
    pub enabled_value: toml::Value,
    pub disabled_value: toml::Value,
}

impl ConfigSetting {
    fn new_bool(key: &'static str, enabled: bool) -> Self {
        Self {
            key,
            enabled_value: toml::Value::Boolean(enabled),
            disabled_value: toml::Value::Boolean(!enabled),
        }
    }

    fn new_string(key: &'static str, enabled: &'static str, disabled: &'static str) -> Self {
        Self {
            key,
            enabled_value: toml::Value::String(enabled.to_string()),
            disabled_value: toml::Value::String(disabled.to_string()),
        }
    }
}

/// A feature that can be enabled or disabled
#[derive(Debug)]
pub struct Feature {
    pub name: &'static str,
    pub description: &'static str,
    pub settings: Vec<ConfigSetting>,
    pub dependencies: Vec<&'static str>,
    pub conflicts: Vec<&'static str>,
}

impl Feature {
    /// Enable this feature in the given configuration
    pub fn enable(&self, config: &mut Config) -> Result<()> {
        // Check dependencies
        for dep in &self.dependencies {
            if !is_feature_enabled(dep, config) {
                return Err(anyhow::anyhow!(
                    "Feature '{}' requires '{}' to be enabled first",
                    self.name,
                    dep
                ));
            }
        }

        // Check conflicts
        for conflict in &self.conflicts {
            if is_feature_enabled(conflict, config) {
                return Err(anyhow::anyhow!(
                    "Feature '{}' conflicts with enabled feature '{}'",
                    self.name,
                    conflict
                ));
            }
        }

        // Apply settings
        for setting in &self.settings {
            config
                .set(setting.key, setting.enabled_value.clone())
                .with_context(|| format!("Failed to enable setting '{}'", setting.key))?;
        }

        Ok(())
    }

    /// Disable this feature in the given configuration
    pub fn disable(&self, config: &mut Config) -> Result<()> {
        // Check if any dependent features are enabled
        let dependent_features = find_dependent_features(self.name);
        let mut enabled_dependents = Vec::new();

        for dep in dependent_features {
            if is_feature_enabled(dep, config) {
                enabled_dependents.push(dep);
            }
        }

        if !enabled_dependents.is_empty() {
            return Err(anyhow::anyhow!(
                "Cannot disable '{}' while features that depend on it are enabled: {}",
                self.name,
                enabled_dependents.join(", ")
            ));
        }

        // Apply settings
        for setting in &self.settings {
            config
                .set(setting.key, setting.disabled_value.clone())
                .with_context(|| format!("Failed to disable setting '{}'", setting.key))?;
        }

        Ok(())
    }

    /// Check if this feature is enabled in the given configuration
    pub fn is_enabled(&self, config: &Config) -> bool {
        self.settings.iter().all(|setting| {
            if let Some(current_value) = config.get(setting.key) {
                current_value == setting.enabled_value
            } else {
                false
            }
        })
    }
}

/// Registry of available features
static FEATURES: Lazy<HashMap<&'static str, Feature>> = Lazy::new(|| {
    let mut m = HashMap::new();

    // Devshell auto-activation feature
    m.insert(
        "devshell",
        Feature {
            name: "devshell",
            description: "Automatically activate development shells when entering directories",
            settings: vec![
                ConfigSetting::new_bool("devshell.auto_activate", true),
                ConfigSetting::new_bool("devshell.prefer_direnv", true),
            ],
            dependencies: vec![],
            conflicts: vec![],
        },
    );

    // Path guard feature
    m.insert(
        "strict-path",
        Feature {
            name: "strict-path",
            description: "Enable strict PATH guarding with ultra-strict mode",
            settings: vec![
                ConfigSetting::new_bool("path.guard.enabled", true),
                ConfigSetting::new_bool("path.guard.ultra_strict", true),
            ],
            dependencies: vec![],
            conflicts: vec![],
        },
    );

    // Warp terminal integration feature
    m.insert(
        "warpify",
        Feature {
            name: "warpify",
            description: "Enable Warp terminal integration",
            settings: vec![ConfigSetting::new_bool("warp.warpify.enabled", true)],
            dependencies: vec![],
            conflicts: vec![],
        },
    );

    // Development shell nesting feature
    m.insert(
        "nesting",
        Feature {
            name: "nesting",
            description: "Allow nested development shells",
            settings: vec![ConfigSetting::new_bool("devshell.nesting.allow", true)],
            dependencies: vec!["devshell"],
            conflicts: vec![],
        },
    );

    m
});

/// Get a feature by name
pub fn get_feature(name: &str) -> Option<&'static Feature> {
    FEATURES.get(name)
}

/// List all available features
pub fn list_features() -> Vec<(&'static str, &'static str)> {
    FEATURES
        .iter()
        .map(|(name, feature)| (*name, feature.description))
        .collect()
}

/// Check if a feature is enabled
pub fn is_feature_enabled(name: &str, config: &Config) -> bool {
    if let Some(feature) = get_feature(name) {
        feature.is_enabled(config)
    } else {
        false
    }
}

/// Find features that depend on a given feature
fn find_dependent_features(name: &str) -> Vec<&'static str> {
    FEATURES
        .iter()
        .filter(|(_, feature)| feature.dependencies.contains(&name))
        .map(|(name, _)| *name)
        .collect()
}

/// Enable a feature by name
pub fn enable_feature(name: &str, config: &mut Config) -> Result<()> {
    let feature = get_feature(name).ok_or_else(|| anyhow::anyhow!("Unknown feature: {}", name))?;
    feature.enable(config)
}

/// Disable a feature by name
pub fn disable_feature(name: &str, config: &mut Config) -> Result<()> {
    let feature = get_feature(name).ok_or_else(|| anyhow::anyhow!("Unknown feature: {}", name))?;
    feature.disable(config)
}

/// Get feature status report
pub fn get_feature_status(config: &Config) -> Vec<(&'static str, bool)> {
    FEATURES
        .iter()
        .map(|(name, feature)| (*name, feature.is_enabled(config)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_feature_enable_disable() {
        let mut config = Config::default();

        // Test enabling a feature
        enable_feature("devshell", &mut config).unwrap();
        assert!(is_feature_enabled("devshell", &config));

        // Test disabling a feature
        disable_feature("devshell", &mut config).unwrap();
        assert!(!is_feature_enabled("devshell", &config));
    }

    #[test]
    fn test_feature_dependencies() {
        let mut config = Config::default();

        // Try to enable a feature with unmet dependencies (devshell is on by default)
        disable_feature("devshell", &mut config).unwrap();
        let result = enable_feature("nesting", &mut config);
        assert!(result.is_err());

        // Enable dependency first, then the dependent feature
        enable_feature("devshell", &mut config).unwrap();
        enable_feature("nesting", &mut config).unwrap();
        assert!(is_feature_enabled("nesting", &config));
    }

    #[test]
    fn test_feature_disable_with_dependents() {
        let mut config = Config::default();

        // Enable features
        enable_feature("devshell", &mut config).unwrap();
        enable_feature("nesting", &mut config).unwrap();

        // Try to disable feature with enabled dependents
        let result = disable_feature("devshell", &mut config);
        assert!(result.is_err());

        // Disable dependent first, then dependency
        disable_feature("nesting", &mut config).unwrap();
        disable_feature("devshell", &mut config).unwrap();
        assert!(!is_feature_enabled("devshell", &config));
    }

    #[test]
    fn test_feature_listing() {
        let features = list_features();
        assert!(features.iter().any(|(name, _)| *name == "devshell"));
        assert!(features.iter().any(|(name, _)| *name == "strict-path"));
        assert!(features.iter().any(|(name, _)| *name == "warpify"));
        assert!(features.iter().any(|(name, _)| *name == "nesting"));
    }

    #[test]
    fn test_feature_status() {
        let mut config = Config::default();
        enable_feature("devshell", &mut config).unwrap();

        let status = get_feature_status(&config);
        let devshell_status = status.iter().find(|(name, _)| *name == "devshell").unwrap();
        assert!(devshell_status.1);
    }
}
