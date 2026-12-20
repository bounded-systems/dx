use crate::config::Config;
use crate::xdg_paths::DxPaths;
use anyhow::Result;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Configuration validation error
#[derive(Debug, Clone)]
pub struct ValidationError {
    pub key: String,
    pub message: String,
    pub suggestion: Option<String>,
}

/// Configuration validator
pub struct Validator {
    dx_paths: DxPaths,
    errors: Vec<ValidationError>,
    warnings: Vec<ValidationError>,
}

impl Validator {
    /// Create new validator with DX paths
    pub fn new(dx_paths: DxPaths) -> Self {
        Self {
            dx_paths,
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// Validate configuration and collect errors/warnings
    pub fn validate(&mut self, config: &Config) -> Result<()> {
        // Schema validation
        self.validate_schema(config);

        // Directory permissions and existence
        self.validate_paths(config);

        // Feature compatibility
        self.validate_features(config);

        // Settings compatibility
        self.validate_compatibility(config);

        Ok(())
    }

    /// Validate configuration schema and types
    fn validate_schema(&mut self, config: &Config) {
        // Validate devshell configuration
        if !["ask", "always", "never"].contains(&config.devshell.init.prompt.as_str()) {
            self.add_error(
                "devshell.init.prompt",
                "Invalid prompt value",
                Some("Must be 'ask', 'always', or 'never'"),
            );
        }

        if !["auto", "pure", "default"].contains(&config.devshell.mode.default.as_str()) {
            self.add_error(
                "devshell.mode.default",
                "Invalid mode value",
                Some("Must be 'auto', 'pure', or 'default'"),
            );
        }

        // Check for invalid key combinations
        if config.path.guard_ultra_strict && !config.path.guard_enabled {
            self.add_error(
                "path.guard.ultra_strict",
                "Ultra-strict mode requires path guard to be enabled",
                Some("Enable path guard with: dx config enable strict-path"),
            );
        }
    }

    /// Validate paths and permissions
    fn validate_paths(&mut self, config: &Config) {
        // Check bin directory exists and is writable
        let bin_dir = self.dx_paths.bin_root();
        if !bin_dir.exists() {
            self.add_warning(
                "paths.bin",
                &format!("Bin directory does not exist: {}", bin_dir.display()),
                Some("Run: dx env ensure-bin"),
            );
        } else if !is_writable(&bin_dir) {
            self.add_error(
                "paths.bin",
                &format!("Bin directory not writable: {}", bin_dir.display()),
                Some("Check permissions and ownership"),
            );
        }

        // Check config directory exists and is writable
        let config_dir = &self.dx_paths.config_root;
        if !config_dir.exists() {
            self.add_warning(
                "paths.config",
                &format!("Config directory does not exist: {}", config_dir.display()),
                Some("Directory will be created when needed"),
            );
        } else if !is_writable(config_dir) {
            self.add_error(
                "paths.config",
                &format!("Config directory not writable: {}", config_dir.display()),
                Some("Check permissions and ownership"),
            );
        }
    }

    /// Validate feature compatibility
    fn validate_features(&mut self, config: &Config) {
        // Track enabled features for dependency checking
        let mut enabled_features = HashSet::new();

        // Check devshell features
        if config.devshell.auto_activate {
            enabled_features.insert("devshell");
        }
        if config.devshell.nesting.allow {
            enabled_features.insert("nesting");
            if !enabled_features.contains("devshell") {
                self.add_error(
                    "devshell.nesting.allow",
                    "Nesting requires devshell feature to be enabled",
                    Some("Enable devshell with: dx config enable devshell"),
                );
            }
        }

        // Check path features
        if config.path.guard_ultra_strict {
            enabled_features.insert("strict-path");
        }

        // Check warp features
        if config.warp.warpify_enabled {
            enabled_features.insert("warpify");
        }

        // Cross-feature compatibility
        if enabled_features.contains("warpify") && enabled_features.contains("strict-path") {
            self.add_warning(
                "features.warp",
                "Warp integration may have issues with ultra-strict path mode",
                Some("Consider disabling strict-path if Warp features are needed"),
            );
        }
    }

    /// Validate setting compatibility
    fn validate_compatibility(&mut self, config: &Config) {
        // Check for common misconfigurations
        if config.path.guard_ultra_strict {
            // Warn about potentially blocked tools
            let common_tools = ["git", "cargo", "rustc", "npm", "node"];
            for tool in common_tools {
                if !is_tool_allowed(tool, &self.dx_paths) {
                    self.add_warning(
                        &format!("tools.{}", tool),
                        &format!("Tool '{}' may be blocked by ultra-strict path mode", tool),
                        Some("Consider adding to DX_ALLOWED_PATHS or using dx run tool"),
                    );
                }
            }
        }

        // Environment detection
        if std::env::var("SHELL").unwrap_or_default().contains("zsh") && config.warp.warpify_enabled
        {
            // Check zsh configuration for Warp compatibility
            let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"));
            if !home.join(".zshrc").exists() {
                self.add_warning(
                    "warp.zsh",
                    "No .zshrc found - Warp integration may not work correctly",
                    Some("Create .zshrc or disable warpify with: dx config disable warpify"),
                );
            }
        }
    }

    /// Add validation error
    fn add_error(&mut self, key: &str, message: &str, suggestion: Option<&str>) {
        self.errors.push(ValidationError {
            key: key.to_string(),
            message: message.to_string(),
            suggestion: suggestion.map(|s| s.to_string()),
        });
    }

    /// Add validation warning
    fn add_warning(&mut self, key: &str, message: &str, suggestion: Option<&str>) {
        self.warnings.push(ValidationError {
            key: key.to_string(),
            message: message.to_string(),
            suggestion: suggestion.map(|s| s.to_string()),
        });
    }

    /// Get validation results
    pub fn results(&self) -> ValidationResults {
        ValidationResults {
            errors: self.errors.clone(),
            warnings: self.warnings.clone(),
        }
    }

    /// Check if validation passed (no errors)
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Validation results containing errors and warnings
#[derive(Debug, Clone)]
pub struct ValidationResults {
    pub errors: Vec<ValidationError>,
    pub warnings: Vec<ValidationError>,
}

impl ValidationResults {
    /// Format validation results as text
    pub fn format_text(&self) -> String {
        let mut output = String::new();

        if !self.errors.is_empty() {
            output.push_str("\nErrors:\n");
            for error in &self.errors {
                output.push_str(&format!("  • {}: {}\n", error.key, error.message));
                if let Some(suggestion) = &error.suggestion {
                    output.push_str(&format!("    ↳ {}\n", suggestion));
                }
            }
        }

        if !self.warnings.is_empty() {
            output.push_str("\nWarnings:\n");
            for warning in &self.warnings {
                output.push_str(&format!("  • {}: {}\n", warning.key, warning.message));
                if let Some(suggestion) = &warning.suggestion {
                    output.push_str(&format!("    ↳ {}\n", suggestion));
                }
            }
        }

        if self.errors.is_empty() && self.warnings.is_empty() {
            output.push_str("\nConfiguration valid ✓\n");
        }

        output
    }

    /// Format validation results as JSON
    pub fn format_json(&self) -> serde_json::Value {
        use serde_json::json;
        json!({
            "valid": self.errors.is_empty(),
            "errors": self.errors.iter().map(|e| json!({
                "key": e.key,
                "message": e.message,
                "suggestion": e.suggestion
            })).collect::<Vec<_>>(),
            "warnings": self.warnings.iter().map(|w| json!({
                "key": w.key,
                "message": w.message,
                "suggestion": w.suggestion
            })).collect::<Vec<_>>()
        })
    }
}

/// Check if a path is writable
fn is_writable(path: &Path) -> bool {
    if !path.exists() {
        return false;
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path.join(".dx-write-test"))
        .map(|_| true)
        .unwrap_or(false)
}

/// Check if a tool would be allowed by PATH restrictions
fn is_tool_allowed(tool: &str, dx_paths: &DxPaths) -> bool {
    // Tool is allowed if it's in ~/.dx/bin or /bin
    let bin_path = dx_paths.bin_root().join(tool);
    let system_path = Path::new("/bin").join(tool);
    bin_path.exists() || system_path.exists()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tempfile::TempDir;

    fn setup_test_paths() -> (TempDir, DxPaths) {
        let temp = TempDir::new().unwrap();
        let dx_paths = DxPaths::new().unwrap();
        std::fs::create_dir_all(temp.path().join("bin")).unwrap();
        std::fs::create_dir_all(temp.path().join("config")).unwrap();
        (temp, dx_paths)
    }

    #[test]
    fn test_schema_validation() {
        let (_temp, dx_paths) = setup_test_paths();
        let mut validator = Validator::new(dx_paths);

        let mut config = Config::default();
        config.devshell.init.prompt = "invalid".into();

        validator.validate(&config).unwrap();
        assert!(!validator.is_valid());
        assert!(validator
            .errors
            .iter()
            .any(|e| e.key == "devshell.init.prompt"));
    }

    #[test]
    fn test_path_validation() {
        let (temp, dx_paths) = setup_test_paths();
        let mut validator = Validator::new(dx_paths);

        // Make bin directory read-only
        let bin_dir = temp.path().join("bin");
        std::fs::set_permissions(&bin_dir, std::fs::Permissions::from_mode(0o444)).unwrap();

        validator.validate(&Config::default()).unwrap();
        assert!(validator.warnings.iter().any(|w| w.key == "paths.bin"));
    }

    #[test]
    fn test_feature_validation() {
        let (_temp, dx_paths) = setup_test_paths();
        let mut validator = Validator::new(dx_paths);

        let mut config = Config::default();
        config.devshell.nesting.allow = true;
        config.devshell.auto_activate = false;

        validator.validate(&config).unwrap();
        assert!(!validator.is_valid());
        assert!(validator
            .errors
            .iter()
            .any(|e| e.key == "devshell.nesting.allow"));
    }

    #[test]
    fn test_compatibility_validation() {
        let (_temp, dx_paths) = setup_test_paths();
        let mut validator = Validator::new(dx_paths);

        let mut config = Config::default();
        config.path.guard_ultra_strict = true;
        config.warp.warpify_enabled = true;

        validator.validate(&config).unwrap();
        assert!(validator.warnings.iter().any(|w| w.key == "features.warp"));
    }

    #[test]
    fn test_validation_results_format() {
        let results = ValidationResults {
            errors: vec![ValidationError {
                key: "test.key".into(),
                message: "Test error".into(),
                suggestion: Some("Fix it".into()),
            }],
            warnings: vec![ValidationError {
                key: "test.warn".into(),
                message: "Test warning".into(),
                suggestion: None,
            }],
        };

        let text = results.format_text();
        assert!(text.contains("Errors:"));
        assert!(text.contains("Test error"));
        assert!(text.contains("Fix it"));
        assert!(text.contains("Warnings:"));
        assert!(text.contains("Test warning"));

        let json = results.format_json();
        assert_eq!(json["valid"], false);
        assert_eq!(json["errors"][0]["key"], "test.key");
        assert_eq!(json["warnings"][0]["key"], "test.warn");
    }
}
