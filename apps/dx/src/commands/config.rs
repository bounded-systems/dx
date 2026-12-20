use crate::config::{self, env, features};
use crate::errors::{DxError, DxErrorCode, Result};
use crate::DxExit;
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::json;

/// Format for config output
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum OutputFormat {
    Text,
    Json,
    Toml,
}

impl std::fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OutputFormat::Text => write!(f, "text"),
            OutputFormat::Json => write!(f, "json"),
            OutputFormat::Toml => write!(f, "toml"),
        }
    }
}

/// Command for managing dx configuration
#[derive(Parser, Debug)]
pub struct ConfigCmd {
    #[command(subcommand)]
    pub action: ConfigAction,
}

#[derive(Subcommand, Debug)]
pub enum ConfigAction {
    /// Get value of a config key
    Get {
        /// Config key path (e.g. "devshell.auto_activate")
        key: String,
    },

    /// Set value for a config key
    Set {
        /// Config key path (e.g. "devshell.auto_activate")
        key: String,
        /// Value to set
        value: String,
    },

    /// Unset (remove) a config key
    Unset {
        /// Config key path (e.g. "devshell.auto_activate")
        key: String,
    },

    /// Show current configuration
    Show {
        /// Output format
        #[arg(value_enum, long, default_value = "text")]
        format: OutputFormat,
    },

    /// Enable a feature
    Enable {
        /// Feature to enable
        feature: String,
    },

    /// Disable a feature
    Disable {
        /// Feature to disable
        feature: String,
    },

    /// Show configuration diagnostics
    Doctor,
}

impl ConfigCmd {
    pub fn exec(&self) -> Result<DxExit> {
        match &self.action {
            ConfigAction::Get { key } => handle_get(key).map(|_| DxExit::Ok),
            ConfigAction::Set { key, value } => handle_set(key, value).map(|_| DxExit::Ok),
            ConfigAction::Unset { key } => handle_unset(key).map(|_| DxExit::Ok),
            ConfigAction::Show { format } => handle_show(*format).map(|_| DxExit::Ok),
            ConfigAction::Enable { feature } => handle_enable(feature).map(|_| DxExit::Ok),
            ConfigAction::Disable { feature } => handle_disable(feature).map(|_| DxExit::Ok),
            ConfigAction::Doctor => handle_doctor().map(|_| DxExit::Ok),
        }
    }
}

fn handle_get(key: &str) -> Result<()> {
    let config = config::Config::load()?;

    if let Some(value) = config.get(key) {
        // Show environment override if present
        if env::has_env_override(key) {
            if let Some(env_var) = env::get_env_var_name(key) {
                eprintln!("note: Value overridden by {} environment variable", env_var);
            }
        }

        // Print just the value, without type information
        match value {
            toml::Value::String(s) => println!("{}", s),
            toml::Value::Integer(i) => println!("{}", i),
            toml::Value::Float(f) => println!("{}", f),
            toml::Value::Boolean(b) => println!("{}", b),
            toml::Value::Datetime(dt) => println!("{}", dt),
            toml::Value::Array(arr) => {
                println!(
                    "{}",
                    serde_json::to_string(&arr).map_err(|e| DxError::new(
                        DxErrorCode::DXE1010,
                        format!("Failed to format array: {}", e)
                    ))?
                );
            }
            toml::Value::Table(table) => {
                println!(
                    "{}",
                    serde_json::to_string(&table).map_err(|e| DxError::new(
                        DxErrorCode::DXE1010,
                        format!("Failed to format table: {}", e)
                    ))?
                );
            }
        }
        Ok(())
    } else {
        Err(DxError::new(
            DxErrorCode::DXE1010,
            format!("Config key not found: {}", key),
        ))
    }
}

fn handle_set(key: &str, value_str: &str) -> Result<()> {
    let mut config = config::Config::load()?;

    // Parse value based on key's expected type
    let value = match key.split('.').collect::<Vec<_>>().as_slice() {
        ["devshell", "auto_activate"]
        | ["devshell", "prefer_direnv"]
        | ["devshell", "nesting", "allow"]
        | ["path", "guard", "enabled"]
        | ["path", "guard", "ultra_strict"]
        | ["path", "guard", "disabled"]
        | ["warp", "warpify", "enabled"] => parse_bool_value(value_str)?,
        ["devshell", "init", "prompt"] => {
            if !["ask", "always", "never"].contains(&value_str) {
                return Err(DxError::new(
                    DxErrorCode::DXE1010,
                    "Invalid prompt value. Must be 'ask', 'always', or 'never'".to_string(),
                ));
            }
            toml::Value::String(value_str.to_string())
        }
        ["devshell", "mode", "default"] => {
            if !["auto", "pure", "default"].contains(&value_str) {
                return Err(DxError::new(
                    DxErrorCode::DXE1010,
                    "Invalid mode value. Must be 'auto', 'pure', or 'default'".to_string(),
                ));
            }
            toml::Value::String(value_str.to_string())
        }
        _ => {
            return Err(DxError::new(
                DxErrorCode::DXE1010,
                format!("Unknown or invalid config key: {}", key),
            ));
        }
    };

    config.set(key, value.clone())?;
    config.save()?;

    // Show environment variable info if relevant
    if let Some(env_var) = env::get_env_var_name(key) {
        eprintln!(
            "note: This setting can be overridden with the {} environment variable",
            env_var
        );
    }

    Ok(())
}

fn handle_unset(key: &str) -> Result<()> {
    let mut config = config::Config::load()?;
    config.unset(key)?;
    config.save()?;

    // Show environment variable info if relevant
    if let Some(env_var) = env::get_env_var_name(key) {
        eprintln!(
            "note: This setting can be overridden with the {} environment variable",
            env_var
        );
    }

    Ok(())
}

fn handle_show(format: OutputFormat) -> Result<()> {
    let config = config::Config::load()?;

    match format {
        OutputFormat::Json => {
            let json = json!({
                "config": serde_json::to_value(&config)
                    .map_err(|e| DxError::new(DxErrorCode::DXE1010, format!("Failed to serialize config: {}", e)))?,
                "features": features::get_feature_status(&config)
                    .into_iter()
                    .collect::<std::collections::HashMap<_, _>>(),
                "environment_overrides": ENV_MAP.iter()
                    .filter(|(_, env_var)| std::env::var(env_var).is_ok())
                    .map(|(key, env_var)| (*key, *env_var))
                    .collect::<std::collections::HashMap<_, _>>(),
            });
            println!(
                "{}",
                serde_json::to_string_pretty(&json).map_err(|e| DxError::new(
                    DxErrorCode::DXE1010,
                    format!("Failed to format JSON: {}", e)
                ))?
            );
        }
        OutputFormat::Toml => {
            println!(
                "{}",
                toml::to_string_pretty(&config).map_err(|e| DxError::new(
                    DxErrorCode::DXE1010,
                    format!("Failed to format TOML: {}", e)
                ))?
            );
        }
        OutputFormat::Text => {
            println!("Configuration:");

            // Development shell settings
            println!("\nDevelopment Shell:");
            println!("  Auto-activate: {}", config.devshell.auto_activate);
            println!("  Prefer direnv: {}", config.devshell.prefer_direnv);
            println!("  Init prompt: {}", config.devshell.init.prompt);
            println!("  Default mode: {}", config.devshell.mode.default);
            println!("  Allow nesting: {}", config.devshell.nesting.allow);

            // Path settings
            println!("\nPath Guard:");
            println!("  Enabled: {}", config.path.guard_enabled);
            println!("  Ultra-strict mode: {}", config.path.guard_ultra_strict);
            println!("  Disabled (override): {}", config.path.guard_disabled);

            // Warp settings
            println!("\nWarp Integration:");
            println!("  Enabled: {}", config.warp.warpify_enabled);

            // Features
            println!("\nEnabled Features:");
            for (name, enabled) in features::get_feature_status(&config) {
                if enabled {
                    println!("  • {}", name);
                }
            }

            // Environment overrides
            let overrides: Vec<_> = ENV_MAP
                .iter()
                .filter(|(_, env_var)| std::env::var(env_var).is_ok())
                .collect();

            if !overrides.is_empty() {
                println!("\nActive Environment Overrides:");
                for (key, env_var) in overrides {
                    if let Ok(value) = std::env::var(env_var) {
                        println!("  {} = {} (from {})", key, value, env_var);
                    }
                }
            }
        }
    }

    Ok(())
}

fn handle_enable(feature: &str) -> Result<()> {
    let mut config = config::Config::load()?;
    features::enable_feature(feature, &mut config)?;
    config.save()?;

    // Show relevant environment variables
    if let Some(feature_obj) = features::get_feature(feature) {
        for setting in &feature_obj.settings {
            if let Some(env_var) = env::get_env_var_name(setting.key) {
                eprintln!(
                    "note: {} can be overridden with the {} environment variable",
                    setting.key, env_var
                );
            }
        }
    }

    Ok(())
}

fn handle_disable(feature: &str) -> Result<()> {
    let mut config = config::Config::load()?;
    features::disable_feature(feature, &mut config)?;
    config.save()?;
    Ok(())
}

fn handle_doctor() -> Result<()> {
    let config = config::Config::load()?;

    // Check file permissions and location
    let dx_paths = crate::xdg_paths::DxPaths::new()?;
    let config_path = dx_paths.startup_toml();
    let config_dir = config_path
        .parent()
        .ok_or_else(|| DxError::new(DxErrorCode::DXE1010, "Invalid config path".to_string()))?;

    // Basic checks
    println!("Configuration Check:");
    println!("  • Config directory: {}", config_dir.display());
    if config_path.exists() {
        println!("  • Config file: {} (exists)", config_path.display());
    } else {
        println!(
            "  • Config file: {} (using defaults)",
            config_path.display()
        );
    }

    // Feature dependency validation
    println!("\nFeature Dependencies:");
    let enabled_features: Vec<_> = features::get_feature_status(&config)
        .into_iter()
        .filter(|(_, enabled)| *enabled)
        .map(|(name, _)| name)
        .collect();

    for feature in &enabled_features {
        if let Some(feature_obj) = features::get_feature(feature) {
            for dep in &feature_obj.dependencies {
                if !enabled_features.contains(dep) {
                    println!(
                        "  ⚠ Warning: Feature '{}' requires '{}' but it's not enabled",
                        feature, dep
                    );
                }
            }
        }
    }

    // Environment override check
    let overrides: Vec<_> = ENV_MAP
        .iter()
        .filter(|(_, env_var)| std::env::var(env_var).is_ok())
        .collect();

    if !overrides.is_empty() {
        println!("\nActive Environment Overrides:");
        for (key, env_var) in overrides {
            println!("  • {} overridden by {}", key, env_var);
        }
    }

    // Path validation
    if config.path.guard_enabled {
        println!("\nPath Guard Settings:");
        println!("  • Guard enabled: {}", config.path.guard_enabled);
        println!("  • Ultra-strict mode: {}", config.path.guard_ultra_strict);

        if config.path.guard_ultra_strict {
            if let Ok(path) = std::env::var("PATH") {
                let paths: Vec<_> = path.split(':').collect();
                println!("\nPath Entries:");
                for path in paths {
                    let allowed = path == "/bin"
                        || path.starts_with("~/.dx/bin")
                        || path.starts_with(&format!("{}", dx_paths.bin_root().display()));
                    if allowed {
                        println!("  ✓ {} (allowed)", path);
                    } else {
                        println!("  ! {} (blocked by ultra-strict mode)", path);
                    }
                }
            }
        }
    }

    Ok(())
}

/// Parse string into boolean TOML value
fn parse_bool_value(value_str: &str) -> Result<toml::Value> {
    match value_str.to_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Ok(toml::Value::Boolean(true)),
        "false" | "0" | "no" | "off" => Ok(toml::Value::Boolean(false)),
        _ => Err(DxError::new(
            DxErrorCode::DXE1010,
            format!(
                "Invalid boolean value: {}. Use true/false, 1/0, yes/no, or on/off",
                value_str
            ),
        )),
    }
}

// Environment variable mapping (also used by env module)
pub(crate) static ENV_MAP: &[(&str, &str)] = &[
    ("devshell.auto_activate", "DX_DEVSHELL_AUTO"),
    ("devshell.prefer_direnv", "DX_PREFER_DIRENV"),
    ("devshell.init.prompt", "DX_DEVSHELL_INIT_PROMPT"),
    ("devshell.mode.default", "DX_ENV_MODE"),
    ("devshell.nesting.allow", "DX_ALLOW_NESTED"),
    ("path.guard.enabled", "DX_PATH_GUARD"),
    ("path.guard.ultra_strict", "DX_ULTRA_STRICT"),
    ("path.guard.disabled", "DX_PATH_DISABLED"),
    ("warp.warpify.enabled", "DX_WARPIFY"),
];
