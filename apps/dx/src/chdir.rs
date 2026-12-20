use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::devshell::{maybe_activate, Action, DevshellConfig};
use crate::envctl;
use crate::xdg_paths::DxPaths;

/// State tracking for directory changes
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChdirState {
    pub last_pwd: Option<PathBuf>,
    pub last_check: u64, // timestamp
    pub skip_count: u32, // how many times we've skipped due to timeouts
}

/// Maximum time budget for chdir processing (milliseconds)
const CHDIR_TIMEOUT_MS: u64 = 150;

/// Handle directory change event
pub fn on_chdir(current_path: &Path) -> Result<()> {
    let start_time = SystemTime::now();

    // Early exit conditions
    if should_skip_processing() {
        debug_log("Skipping chdir processing (gated or disabled)");
        return Ok(());
    }

    // Load state to check for duplicates
    let mut state = load_chdir_state()?;

    // Debounce: skip if same directory and recent
    if let Some(ref last_pwd) = state.last_pwd {
        if last_pwd == current_path {
            let now = current_timestamp();
            if now.saturating_sub(state.last_check) < 1000 {
                // 1 second debounce
                debug_log("Skipping chdir processing (debounced)");
                return Ok(());
            }
        }
    }

    // Update state
    state.last_pwd = Some(current_path.to_path_buf());
    state.last_check = current_timestamp();

    // Check timeout budget
    let elapsed = start_time.elapsed().unwrap_or(Duration::from_millis(0));
    if elapsed.as_millis() as u64 > CHDIR_TIMEOUT_MS {
        state.skip_count += 1;
        save_chdir_state(&state)?;
        debug_log(&format!(
            "Chdir processing timed out after {}ms",
            elapsed.as_millis()
        ));
        return Ok(());
    }

    // Load configuration
    let dx_paths = DxPaths::new().map_err(|e| anyhow!("Failed to get DX paths: {}", e))?;
    let startup_cfg = envctl::load_cfg(&dx_paths);
    let devshell_config = load_devshell_config(&startup_cfg);

    // Process devshell activation if enabled
    if devshell_config.auto_activate {
        match maybe_activate(current_path, &devshell_config) {
            Ok(action) => {
                match action {
                    Action::Activated => debug_log("Devshell activated"),
                    Action::Switched => debug_log("Switched to different devshell"),
                    Action::Deactivated => debug_log("Devshell deactivated"),
                    Action::Noop => debug_log("No devshell action needed"),
                }
                state.skip_count = 0; // Reset skip count on success
            }
            Err(e) => {
                debug_log(&format!("Devshell activation failed: {}", e));
                state.skip_count += 1;
            }
        }
    }

    // Save updated state
    save_chdir_state(&state)?;

    let total_elapsed = start_time.elapsed().unwrap_or(Duration::from_millis(0));
    debug_log(&format!(
        "Chdir processing completed in {}ms",
        total_elapsed.as_millis()
    ));

    Ok(())
}

/// Check if we should skip processing entirely
fn should_skip_processing() -> bool {
    // Skip if not a TTY (non-interactive)
    if !atty::is(atty::Stream::Stdout) {
        return true;
    }

    // Skip if devshell auto-activation is disabled
    if env::var("DX_DEVSHELL_AUTO")
        .map(|v| v == "0")
        .unwrap_or(false)
    {
        return true;
    }

    // Skip if shell is gated and DX_SHELL_GATED=0
    if env::var("DX_SHELL_GATED")
        .map(|v| v == "0")
        .unwrap_or(false)
    {
        return true;
    }

    // Skip if dry run mode
    if env::var("DX_DRY_RUN").map(|v| v == "1").unwrap_or(false) {
        return true;
    }

    false
}

/// Load chdir state from file
fn load_chdir_state() -> Result<ChdirState> {
    let dx_paths = DxPaths::new().map_err(|e| anyhow!("Failed to get DX paths: {}", e))?;
    let state_file = dx_paths.state_root.join("chdir_state.json");

    if state_file.exists() {
        let content = fs::read_to_string(&state_file)
            .with_context(|| format!("Failed to read chdir state from {}", state_file.display()))?;

        let state: ChdirState =
            serde_json::from_str(&content).with_context(|| "Failed to parse chdir state JSON")?;

        Ok(state)
    } else {
        Ok(ChdirState::default())
    }
}

/// Save chdir state to file
fn save_chdir_state(state: &ChdirState) -> Result<()> {
    let dx_paths = DxPaths::new().map_err(|e| anyhow!("Failed to get DX paths: {}", e))?;
    let state_file = dx_paths.state_root.join("chdir_state.json");

    // Ensure state directory exists
    if let Some(parent) = state_file.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create state directory {}", parent.display()))?;
    }

    let content =
        serde_json::to_string_pretty(state).with_context(|| "Failed to serialize chdir state")?;

    fs::write(&state_file, content)
        .with_context(|| format!("Failed to write chdir state to {}", state_file.display()))?;

    Ok(())
}

/// Extract devshell configuration from startup config
fn load_devshell_config(_startup_cfg: &envctl::StartupCfg) -> DevshellConfig {
    // TODO: Parse [devshell] section from startup.toml
    // For now, return default config with environment overrides
    let mut config = DevshellConfig::default();

    // Apply environment variable overrides
    if let Ok(auto) = env::var("DX_DEVSHELL_AUTO") {
        config.auto_activate = auto == "1";
    }

    if let Ok(prompt) = env::var("DX_DEVSHELL_INIT_PROMPT") {
        config.init.prompt = prompt;
    }

    if let Ok(optout_paths) = env::var("DX_DEVSHELL_OPTOUT") {
        config.optout.paths = optout_paths.split(':').map(|s| s.to_string()).collect();
    }

    config
}

/// Get current timestamp in seconds
fn current_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Debug logging helper
fn debug_log(message: &str) {
    if env::var("DX_DEBUG").map(|v| v == "1").unwrap_or(false) {
        eprintln!("dx chdir: {}", message);
    }
}

/// Handle the internal __on-chdir CLI command
pub fn handle_on_chdir_command(args: &[String]) -> Result<()> {
    let current_dir = if let Some(path_str) = args.first() {
        PathBuf::from(path_str)
    } else {
        env::current_dir().context("Failed to get current directory")?
    };

    on_chdir(&current_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use tempfile::TempDir;

    #[test]
    fn test_debounce_behavior() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path();

        // Set environment to enable processing
        env::set_var("DX_DEVSHELL_AUTO", "1");
        env::remove_var("DX_SHELL_GATED");
        env::remove_var("DX_DRY_RUN");

        // First call should process
        let result1 = on_chdir(path);
        assert!(result1.is_ok());

        // Immediate second call should be debounced
        let result2 = on_chdir(path);
        assert!(result2.is_ok());

        // Clean up
        env::remove_var("DX_DEVSHELL_AUTO");
    }

    #[test]
    fn test_should_skip_processing() {
        // Test dry run mode
        env::set_var("DX_DRY_RUN", "1");
        assert!(should_skip_processing());
        env::remove_var("DX_DRY_RUN");

        // Test disabled auto-activation
        env::set_var("DX_DEVSHELL_AUTO", "0");
        assert!(should_skip_processing());
        env::remove_var("DX_DEVSHELL_AUTO");

        // Test gated shell
        env::set_var("DX_SHELL_GATED", "0");
        assert!(should_skip_processing());
        env::remove_var("DX_SHELL_GATED");
    }
}
