use crate::config::{Config, DevshellConfig, PathConfig, WarpConfig};
use anyhow::Result;
use std::env;

/// A map of config keys to their environment variable names
const ENV_MAP: &[(&str, &str)] = &[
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

/// Load configuration with environment variable overrides
pub fn load_with_env() -> Result<Config> {
    let mut config = Config::load()?;
    apply_env_overrides(&mut config);
    Ok(config)
}

/// Apply environment variable overrides to config
pub fn apply_env_overrides(config: &mut Config) {
    // DevshellConfig overrides
    if let Ok(val) = env::var("DX_DEVSHELL_AUTO") {
        config.devshell.auto_activate = parse_bool_env(&val);
    }
    if let Ok(val) = env::var("DX_PREFER_DIRENV") {
        config.devshell.prefer_direnv = parse_bool_env(&val);
    }
    if let Ok(val) = env::var("DX_DEVSHELL_INIT_PROMPT") {
        if ["ask", "always", "never"].contains(&val.as_str()) {
            config.devshell.init.prompt = val;
        }
    }
    if let Ok(val) = env::var("DX_ENV_MODE") {
        if ["auto", "pure", "default"].contains(&val.as_str()) {
            config.devshell.mode.default = val;
        }
    }
    if let Ok(val) = env::var("DX_ALLOW_NESTED") {
        config.devshell.nesting.allow = parse_bool_env(&val);
    }

    // PathConfig overrides
    if let Ok(val) = env::var("DX_PATH_GUARD") {
        config.path.guard_enabled = parse_bool_env(&val);
    }
    if let Ok(val) = env::var("DX_ULTRA_STRICT") {
        config.path.guard_ultra_strict = parse_bool_env(&val);
    }
    if let Ok(val) = env::var("DX_PATH_DISABLED") {
        config.path.guard_disabled = parse_bool_env(&val);
    }

    // WarpConfig overrides
    if let Ok(val) = env::var("DX_WARPIFY") {
        config.warp.warpify_enabled = parse_bool_env(&val);
    }
}

/// Parse boolean environment variable value
fn parse_bool_env(val: &str) -> bool {
    match val {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => false,
    }
}

/// Check if a config key has an environment override
pub fn has_env_override(key: &str) -> bool {
    ENV_MAP
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, env_var)| env::var(env_var).is_ok())
        .unwrap_or(false)
}

/// Get the environment variable name for a config key
pub fn get_env_var_name(key: &str) -> Option<&str> {
    ENV_MAP
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, env_var)| *env_var)
}

/// Generate documentation about environment variables
pub fn generate_env_docs() -> String {
    let mut docs = String::from("Environment Variables for dx Configuration\n\n");

    // Devshell section
    docs.push_str("Development Shell Settings:\n");
    docs.push_str("  DX_DEVSHELL_AUTO=[0|1]     Auto-activate development shells\n");
    docs.push_str("  DX_PREFER_DIRENV=[0|1]     Prefer direnv for shell activation\n");
    docs.push_str("  DX_DEVSHELL_INIT_PROMPT    Shell init prompt (ask|always|never)\n");
    docs.push_str("  DX_ENV_MODE                Default shell mode (auto|pure|default)\n");
    docs.push_str("  DX_ALLOW_NESTED=[0|1]      Allow nested development shells\n\n");

    // Path section
    docs.push_str("Path Guard Settings:\n");
    docs.push_str("  DX_PATH_GUARD=[0|1]        Enable PATH guard\n");
    docs.push_str("  DX_ULTRA_STRICT=[0|1]      Enable ultra-strict PATH mode\n\n");

    // Warp section
    docs.push_str("Warp Integration:\n");
    docs.push_str("  DX_WARPIFY=[0|1]           Enable Warp terminal integration\n\n");

    // Notes
    docs.push_str("Notes:\n");
    docs.push_str("- Boolean values accept: 1/0, true/false, yes/no, on/off\n");
    docs.push_str("- Environment variables take precedence over config file settings\n");
    docs.push_str("- Settings persist in config file unless overridden by environment\n");

    docs
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn test_parse_bool_env() {
        assert!(parse_bool_env("1"));
        assert!(parse_bool_env("true"));
        assert!(parse_bool_env("yes"));
        assert!(parse_bool_env("on"));

        assert!(!parse_bool_env("0"));
        assert!(!parse_bool_env("false"));
        assert!(!parse_bool_env("no"));
        assert!(!parse_bool_env("off"));

        assert!(!parse_bool_env("invalid"));
    }

    #[test]
    fn test_env_overrides() {
        let mut config = Config::default();

        // Set some environment variables
        env::set_var("DX_DEVSHELL_AUTO", "0");
        env::set_var("DX_ENV_MODE", "pure");
        env::set_var("DX_PATH_GUARD", "0");

        apply_env_overrides(&mut config);

        assert!(!config.devshell.auto_activate);
        assert_eq!(config.devshell.mode.default, "pure");
        assert!(!config.path.guard_enabled);

        // Clean up
        env::remove_var("DX_DEVSHELL_AUTO");
        env::remove_var("DX_ENV_MODE");
        env::remove_var("DX_PATH_GUARD");
    }

    #[test]
    fn test_has_env_override() {
        env::set_var("DX_DEVSHELL_AUTO", "1");
        assert!(has_env_override("devshell.auto_activate"));
        assert!(!has_env_override("invalid.key"));
        env::remove_var("DX_DEVSHELL_AUTO");
    }

    #[test]
    fn test_get_env_var_name() {
        assert_eq!(
            get_env_var_name("devshell.auto_activate"),
            Some("DX_DEVSHELL_AUTO")
        );
        assert_eq!(get_env_var_name("invalid.key"), None);
    }
}
