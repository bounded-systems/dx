use anyhow::Result;
use std::fs::{self, File};
use std::path::PathBuf;

/// Get config file path (~/.config/dx/config.toml)
pub fn config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from(format!("{}/.config", std::env::var("HOME").unwrap())))
        .join("dx")
        .join("config.toml")
}

/// Get disabled stamp file path (~/.config/dx/disabled)
pub fn disabled_stamp() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from(format!("{}/.config", std::env::var("HOME").unwrap())))
        .join("dx")
        .join("disabled")
}

/// Get current DX enabled state
pub fn is_enabled() -> Result<bool> {
    // 1. Check stamp file (fastest)
    if disabled_stamp().exists() {
        return Ok(false);
    }

    // 2. Check config file if present
    let cfg_path = config_path();
    if cfg_path.exists() {
        let content = fs::read_to_string(&cfg_path)?;
        if let Ok(doc) = content.parse::<toml_edit::Document>() {
            if let Some(enabled) = doc.get("core").and_then(|t| t.get("enabled")) {
                if let Some(val) = enabled.as_bool() {
                    return Ok(val);
                }
            }
        }
    }

    // Default: enabled
    Ok(true)
}

/// Set the global DX enabled state
pub fn set_enabled(enabled: bool) -> Result<()> {
    // 1. Ensure config dir exists
    let cfg_dir = config_path().parent().unwrap().to_path_buf();
    fs::create_dir_all(&cfg_dir)?;

    // 2. Load existing config or create new
    let cfg_file = config_path();
    let mut doc = if cfg_file.exists() {
        let s = fs::read_to_string(&cfg_file)?;
        s.parse::<toml_edit::Document>()?
    } else {
        toml_edit::Document::new()
    };

    // 3. Update core.enabled
    doc["core"]["enabled"] = toml_edit::value(enabled);

    // 4. Write atomically
    let tmp = cfg_dir.join("config.toml.tmp");
    fs::write(&tmp, doc.to_string())?;
    fs::rename(&tmp, &cfg_file)?;

    // 5. Manage stamp file
    let stamp = disabled_stamp();
    if enabled {
        let _ = fs::remove_file(&stamp);
    } else if !stamp.exists() {
        File::create(&stamp)?;
    }

    Ok(())
}

/// Validate DX state health
pub fn check_state() -> Result<StateHealth> {
    let stamp_exists = disabled_stamp().exists();
    let cfg_enabled = is_enabled()?;
    
    Ok(StateHealth {
        is_healthy: cfg_enabled == !stamp_exists,
        stamp_exists,
        config_enabled: cfg_enabled,
    })
}

#[derive(Debug)]
pub struct StateHealth {
    pub is_healthy: bool,
    pub stamp_exists: bool,
    pub config_enabled: bool,
}
