use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Paths for system commands with fallback support
mod nix_paths {
    use std::ffi::OsStr;
    use std::process::Command;

    /// Try to find a command in common locations
    fn find_command(cmd_name: &str) -> String {
        // Common paths to try in order of preference
        let search_paths = match cmd_name {
            "git" | "direnv" | "nix" => vec![
                format!("/usr/local/bin/{}", cmd_name),
                format!("/opt/homebrew/bin/{}", cmd_name), // macOS Homebrew
                format!("/usr/bin/{}", cmd_name),
            ],
            "uname" => vec!["/usr/bin/uname".to_string(), "/bin/uname".to_string()],
            _ => vec![cmd_name.to_string()],
        };

        // Try each path and return the first one that exists
        for path in &search_paths {
            if std::path::Path::new(path).exists() {
                return path.clone();
            }
        }

        // If none found, try to use 'which' command to find it
        if let Ok(output) = Command::new("/usr/bin/which").arg(cmd_name).output() {
            if output.status.success() {
                if let Ok(path_str) = String::from_utf8(output.stdout) {
                    let path = path_str.trim();
                    if !path.is_empty() && std::path::Path::new(path).exists() {
                        return path.to_string();
                    }
                }
            }
        }

        // Final fallback: just use the command name and hope it's in PATH
        cmd_name.to_string()
    }

    /// Create a Command with the correct path
    pub fn cmd(name: &str) -> std::process::Command {
        let path = find_command(name);
        std::process::Command::new(path)
    }
}

/// Devshell detection and activation modes
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Mode {
    Auto,
    Pure,
    Default,
}

impl std::str::FromStr for Mode {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "auto" => Ok(Mode::Auto),
            "pure" => Ok(Mode::Pure),
            "default" | "impure" => Ok(Mode::Default),
            _ => Err(anyhow!("Invalid mode: {}", s)),
        }
    }
}

impl std::fmt::Display for Mode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Mode::Auto => write!(f, "auto"),
            Mode::Pure => write!(f, "pure"),
            Mode::Default => write!(f, "default"),
        }
    }
}

/// Types of devshell candidates
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CandidateSource {
    Marker,   // .dx-devshell-active
    Envrc,    // .envrc
    Flake,    // flake.nix with devShells
    ShellNix, // shell.nix (legacy)
}

/// A detected devshell candidate
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candidate {
    pub source: CandidateSource,
    pub root_path: PathBuf,
    pub mode: Mode,
    pub precedence: u8,
}

/// Current devshell state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct State {
    pub in_devshell: bool,
    pub source: Option<CandidateSource>,
    pub root_path: Option<PathBuf>,
    pub mode: Option<Mode>,
    pub env_hash: Option<String>,
}

/// Actions that can be taken on devshell state changes
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Activated,
    Switched,
    Deactivated,
    Noop,
}

/// Devshell configuration from startup.toml
#[derive(Debug, Clone, Deserialize)]
pub struct DevshellConfig {
    pub auto_activate: bool,
    pub quiet: bool,
    #[serde(default)]
    pub init: InitConfig,
    pub prefer_direnv: bool,
    pub fallback_print_dev_env: bool,
    #[serde(default)]
    pub search: SearchConfig,
    pub precedence: Vec<String>,
    #[serde(default)]
    pub mode: ModeConfig,
    #[serde(default)]
    pub optout: OptoutConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InitConfig {
    pub prompt: String,      // ask | never | always
    pub track_files: String, // exclude | track
}

impl Default for InitConfig {
    fn default() -> Self {
        Self {
            prompt: "ask".to_string(),
            track_files: "exclude".to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SearchConfig {
    pub up_to: String, // git-root | filesystem-root
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            up_to: "git-root".to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModeConfig {
    pub default: String, // auto | pure | default
}

impl Default for ModeConfig {
    fn default() -> Self {
        Self {
            default: "auto".to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OptoutConfig {
    pub paths: Vec<String>,
}

impl Default for DevshellConfig {
    fn default() -> Self {
        Self {
            auto_activate: true,
            quiet: true,
            init: InitConfig::default(),
            prefer_direnv: true,
            fallback_print_dev_env: true,
            search: SearchConfig::default(),
            precedence: vec![
                "marker".to_string(),
                "envrc".to_string(),
                "flake".to_string(),
                "shellNix".to_string(),
            ],
            mode: ModeConfig::default(),
            optout: OptoutConfig::default(),
        }
    }
}

/// Find git repository root using libgit2
pub fn find_git_root(path: &Path) -> Option<PathBuf> {
    // TODO: Use libgit2-rs when available, for now use git command as fallback
    let output = nix_paths::cmd("git")
        .arg("rev-parse")
        .arg("--show-toplevel")
        .current_dir(path)
        .output()
        .ok()?;

    if output.status.success() {
        let stdout = String::from_utf8(output.stdout).ok()?;
        Some(PathBuf::from(stdout.trim()))
    } else {
        None
    }
}

/// Search for devshell candidates up the directory tree
pub fn search_candidates(path: &Path, config: &DevshellConfig) -> Result<Vec<Candidate>> {
    let mut candidates = Vec::new();
    let mut current_path = path.to_path_buf();

    let search_limit = match config.search.up_to.as_str() {
        "git-root" => find_git_root(path),
        "filesystem-root" => Some(PathBuf::from("/")),
        _ => Some(PathBuf::from("/")),
    };

    loop {
        // Check for opt-out
        if current_path.join(".dx-devshell.ignore").exists() {
            break;
        }

        // Check for candidates in order of precedence
        for (precedence, source_name) in config.precedence.iter().enumerate() {
            let candidate = match source_name.as_str() {
                "marker" => check_marker_candidate(&current_path)?,
                "envrc" => check_envrc_candidate(&current_path)?,
                "flake" => check_flake_candidate(&current_path)?,
                "shellNix" => check_shell_nix_candidate(&current_path, config)?,
                _ => None,
            };

            if let Some(mut candidate) = candidate {
                candidate.precedence = precedence as u8;
                candidates.push(candidate);
            }
        }

        // Stop at search limit
        if let Some(ref limit) = search_limit {
            if current_path == *limit {
                break;
            }
        }

        // Move up one directory
        if let Some(parent) = current_path.parent() {
            current_path = parent.to_path_buf();
        } else {
            break;
        }
    }

    // Sort by precedence (lower number = higher precedence)
    candidates.sort_by_key(|c| c.precedence);
    Ok(candidates)
}

/// Check for marker-based candidate
fn check_marker_candidate(path: &Path) -> Result<Option<Candidate>> {
    let marker_path = path.join(".dx-devshell-active");
    if marker_path.exists() {
        let mode = read_mode(path)?;
        Ok(Some(Candidate {
            source: CandidateSource::Marker,
            root_path: path.to_path_buf(),
            mode,
            precedence: 0,
        }))
    } else {
        Ok(None)
    }
}

/// Check for .envrc-based candidate
fn check_envrc_candidate(path: &Path) -> Result<Option<Candidate>> {
    let envrc_path = path.join(".envrc");
    if envrc_path.exists() {
        let mode = read_mode(path)?;
        Ok(Some(Candidate {
            source: CandidateSource::Envrc,
            root_path: path.to_path_buf(),
            mode,
            precedence: 1,
        }))
    } else {
        Ok(None)
    }
}

/// Check for flake.nix-based candidate
fn check_flake_candidate(path: &Path) -> Result<Option<Candidate>> {
    let flake_path = path.join("flake.nix");
    if flake_path.exists() {
        // TODO: Parse flake.nix to verify devShells exist
        // For now, assume it's valid if flake.nix exists
        let mode = read_mode(path)?;
        Ok(Some(Candidate {
            source: CandidateSource::Flake,
            root_path: path.to_path_buf(),
            mode,
            precedence: 2,
        }))
    } else {
        Ok(None)
    }
}

/// Check for shell.nix-based candidate (legacy)
fn check_shell_nix_candidate(path: &Path, config: &DevshellConfig) -> Result<Option<Candidate>> {
    let shell_nix_path = path.join("shell.nix");
    if shell_nix_path.exists() && config.prefer_direnv {
        // Only consider shell.nix if .envrc also exists or policy allows
        if path.join(".envrc").exists() {
            let mode = read_mode(path)?;
            Ok(Some(Candidate {
                source: CandidateSource::ShellNix,
                root_path: path.to_path_buf(),
                mode,
                precedence: 3,
            }))
        } else {
            Ok(None)
        }
    } else {
        Ok(None)
    }
}

/// Read the mode from .envrc.mode file or environment
pub fn read_mode(path: &Path) -> Result<Mode> {
    // Check environment variable first
    if let Ok(mode_str) = env::var("DX_ENV_MODE") {
        return mode_str.parse();
    }

    // Check .envrc.mode file
    let mode_file = path.join(".envrc.mode");
    if mode_file.exists() {
        let content = fs::read_to_string(&mode_file)
            .with_context(|| format!("Failed to read {}", mode_file.display()))?;
        return content.trim().parse();
    }

    // Default to auto
    Ok(Mode::Auto)
}

/// Get current devshell state from environment and state file
pub fn current_state() -> Result<State> {
    // Check environment variables for current devshell state
    let in_devshell = env::var("IN_NIX_SHELL").is_ok()
        || env::var("NIX_SHELL_NAME").is_ok()
        || env::var("DIRENV_DIR").is_ok()
        || env::var("DX_DEV_SHELL_ACTIVE")
            .map(|v| v == "1")
            .unwrap_or(false);

    // TODO: Read from state file for more detailed state
    Ok(State {
        in_devshell,
        source: None,
        root_path: None,
        mode: None,
        env_hash: None,
    })
}

/// Main activation logic - determines what action to take
pub fn maybe_activate(path: &Path, config: &DevshellConfig) -> Result<Action> {
    // Check if auto-activation is disabled
    if !config.auto_activate
        || env::var("DX_DEVSHELL_AUTO")
            .map(|v| v == "0")
            .unwrap_or(false)
    {
        return Ok(Action::Noop);
    }

    // Check if shell is gated
    if env::var("DX_SHELL_GATED")
        .map(|v| v == "0")
        .unwrap_or(false)
    {
        return Ok(Action::Noop);
    }

    let candidates = search_candidates(path, config)?;
    let current_state = current_state()?;

    // If we found a candidate
    if let Some(candidate) = candidates.first() {
        if current_state.in_devshell {
            // TODO: Check if we need to switch to a different devshell
            Ok(Action::Noop)
        } else {
            // Activate the devshell
            activate_devshell(candidate, config)?;
            Ok(Action::Activated)
        }
    } else if current_state.in_devshell {
        // No candidates found but we're in a devshell - deactivate
        deactivate_devshell(config)?;
        Ok(Action::Deactivated)
    } else {
        // No candidates and not in devshell - no action needed
        Ok(Action::Noop)
    }
}

/// Activate a devshell using the appropriate method
pub fn activate_devshell(candidate: &Candidate, config: &DevshellConfig) -> Result<()> {
    debug_log(&format!("Activating devshell: {:?}", candidate));

    match candidate.source {
        CandidateSource::Envrc | CandidateSource::Marker => {
            if config.prefer_direnv {
                activate_with_direnv(&candidate.root_path, &candidate.mode)
            } else {
                Err(anyhow!(
                    "Direnv activation disabled but candidate requires it"
                ))
            }
        }
        CandidateSource::Flake => {
            if candidate.root_path.join(".envrc").exists() && config.prefer_direnv {
                activate_with_direnv(&candidate.root_path, &candidate.mode)
            } else if config.fallback_print_dev_env {
                activate_with_nix_print_dev_env(&candidate.root_path, &candidate.mode)
            } else {
                Err(anyhow!("No activation method available for flake"))
            }
        }
        CandidateSource::ShellNix => activate_with_direnv(&candidate.root_path, &candidate.mode),
    }
}

/// Activate devshell using direnv
pub fn activate_with_direnv(path: &Path, mode: &Mode) -> Result<()> {
    use std::time::{Duration, Instant};

    let start_time = Instant::now();
    ensure_quiet_logging()?;

    // Check if .envrc needs to be allowed
    let envrc_path = path.join(".envrc");
    if envrc_path.exists() && !is_direnv_allowed(path)? {
        debug_log("Running direnv allow");
        let allow_output = nix_paths::cmd("direnv")
            .arg("allow")
            .arg(".")
            .current_dir(path)
            .env("DIRENV_LOG_FORMAT", "")
            .output()
            .context("Failed to run direnv allow")?;

        if !allow_output.status.success() {
            let stderr = String::from_utf8_lossy(&allow_output.stderr);
            return Err(anyhow!("direnv allow failed: {}", stderr));
        }
    }

    // Check time budget
    if start_time.elapsed() > Duration::from_millis(100) {
        debug_log("Direnv activation timeout during allow");
        return Err(anyhow!("Direnv activation timeout"));
    }

    // Get direnv export
    debug_log("Getting direnv export");
    let output = nix_paths::cmd("direnv")
        .arg("export")
        .arg("zsh")
        .current_dir(path)
        .env("DIRENV_LOG_FORMAT", "")
        .output()
        .context("Failed to run direnv export")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!("direnv export failed: {}", stderr));
    }

    let export_script =
        String::from_utf8(output.stdout).context("direnv export output is not valid UTF-8")?;

    // Apply the export script to current environment
    apply_shell_exports(&export_script)?;

    // Ensure dx markers are set
    env::set_var("DX_DEV_SHELL_ACTIVE", "1");

    // Update state tracking
    save_devshell_state(path, &CandidateSource::Envrc, mode)?;
    ensure_marker(path, true)?;

    debug_log(&format!(
        "Devshell activated via direnv in {}ms",
        start_time.elapsed().as_millis()
    ));

    Ok(())
}

/// Activate devshell using nix print-dev-env (flake fallback)
pub fn activate_with_nix_print_dev_env(path: &Path, mode: &Mode) -> Result<()> {
    use std::time::{Duration, Instant};

    let start_time = Instant::now();

    let attr = match mode {
        Mode::Pure => ".#pure",
        Mode::Default | Mode::Auto => ".#default",
    };

    // Verify the attribute exists first
    debug_log(&format!("Checking if flake attribute {} exists", attr));
    let check_output = nix_paths::cmd("nix")
        .arg("eval")
        .arg("--raw")
        .arg(format!(
            "{}?outputs.devShells.{}.{}",
            attr,
            get_current_system()?,
            get_attr_name(mode)
        ))
        .current_dir(path)
        .output()
        .context("Failed to check flake attribute")?;

    if !check_output.status.success() {
        return Err(anyhow!("Flake attribute {} does not exist", attr));
    }

    // Check time budget
    if start_time.elapsed() > Duration::from_millis(100) {
        debug_log("Nix activation timeout during attribute check");
        return Err(anyhow!("Nix activation timeout"));
    }

    debug_log(&format!("Running nix print-dev-env {}", attr));
    let output = nix_paths::cmd("nix")
        .arg("print-dev-env")
        .arg(attr)
        .arg("--impure") // Allow access to system environment
        .current_dir(path)
        .output()
        .context("Failed to run nix print-dev-env")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!("nix print-dev-env failed: {}", stderr));
    }

    let env_script =
        String::from_utf8(output.stdout).context("nix print-dev-env output is not valid UTF-8")?;

    // Apply the environment script (bash format)
    apply_bash_environment_script(&env_script)?;

    // Ensure dx markers are set (nix print-dev-env might not set these)
    env::set_var("DX_DEV_SHELL_ACTIVE", "1");
    ensure_dx_allowed_paths()?;

    // Update state tracking
    save_devshell_state(path, &CandidateSource::Flake, mode)?;
    ensure_marker(path, true)?;

    debug_log(&format!(
        "Devshell activated via nix print-dev-env in {}ms",
        start_time.elapsed().as_millis()
    ));

    Ok(())
}

/// Deactivate current devshell
pub fn deactivate_devshell(_config: &DevshellConfig) -> Result<()> {
    // TODO: Implement proper deactivation
    env::remove_var("DX_DEV_SHELL_ACTIVE");
    debug_log("Devshell deactivated");
    Ok(())
}

/// Ensure marker file exists or is removed
pub fn ensure_marker(path: &Path, active: bool) -> Result<()> {
    let marker_path = path.join(".dx-devshell-active");

    if active {
        if !marker_path.exists() {
            fs::write(&marker_path, "1")
                .with_context(|| format!("Failed to create marker at {}", marker_path.display()))?;
        }
    } else if marker_path.exists() {
        fs::remove_file(&marker_path)
            .with_context(|| format!("Failed to remove marker at {}", marker_path.display()))?;
    }

    Ok(())
}

/// Ensure quiet logging for direnv and other tools
pub fn ensure_quiet_logging() -> Result<()> {
    if env::var("DIRENV_LOG_FORMAT").is_err() {
        env::set_var("DIRENV_LOG_FORMAT", "");
    }
    Ok(())
}

/// Check if direnv has allowed the .envrc file
fn is_direnv_allowed(path: &Path) -> Result<bool> {
    let output = nix_paths::cmd("direnv")
        .arg("status")
        .current_dir(path)
        .env("DIRENV_LOG_FORMAT", "")
        .output()
        .context("Failed to run direnv status")?;

    if output.status.success() {
        let status_output = String::from_utf8_lossy(&output.stdout);
        // direnv status shows "Found RC allowed true" when allowed
        Ok(status_output.contains("RC allowed true"))
    } else {
        // If direnv status fails, assume not allowed
        Ok(false)
    }
}

/// Apply shell export commands to current environment
fn apply_shell_exports(export_script: &str) -> Result<()> {
    // Parse shell export commands and apply to current environment
    for line in export_script.lines() {
        let line = line.trim();
        if line.starts_with("export ") {
            if let Some(assignment) = line.strip_prefix("export ") {
                if let Some((key, value)) = assignment.split_once('=') {
                    // Handle quoted values
                    let quoted = (value.starts_with('"') && value.ends_with('"'))
                        || (value.starts_with('\'') && value.ends_with('\''));
                    let value = if quoted {
                        &value[1..value.len() - 1]
                    } else {
                        value
                    };
                    env::set_var(key, value);
                    debug_log(&format!("Set env: {}={}", key, value));
                }
            }
        } else if line.starts_with("unset ") {
            if let Some(key) = line.strip_prefix("unset ") {
                env::remove_var(key);
                debug_log(&format!("Unset env: {}", key));
            }
        }
    }
    Ok(())
}

/// Apply bash environment script (from nix print-dev-env)
fn apply_bash_environment_script(script: &str) -> Result<()> {
    // nix print-dev-env outputs bash script that sets variables
    // We need to parse variable assignments and apply them
    for line in script.lines() {
        let line = line.trim();
        if line.starts_with("export ") {
            if let Some(assignment) = line.strip_prefix("export ") {
                if let Some((key, value)) = assignment.split_once('=') {
                    // Handle bash-style quoting
                    let value = if value.starts_with('"') && value.ends_with('"') {
                        &value[1..value.len() - 1]
                    } else if value.starts_with("$\'") && value.ends_with("\'") {
                        // Handle $'...' quoting (bash-style)
                        &value[2..value.len() - 1]
                    } else {
                        value
                    };

                    // Expand common bash variables
                    let expanded_value = expand_bash_variables(value);
                    env::set_var(key, expanded_value);
                    debug_log(&format!("Set env from nix: {}={}", key, value));
                }
            }
        }
    }
    Ok(())
}

/// Expand basic bash variables in values
fn expand_bash_variables(value: &str) -> String {
    let mut result = value.to_string();

    // Replace $VAR and ${VAR} with environment values
    if result.contains('$') {
        // Simple implementation - expand $HOME and other common vars
        if let Ok(home) = env::var("HOME") {
            result = result.replace("$HOME", &home);
            result = result.replace("${HOME}", &home);
        }
        if let Ok(path) = env::var("PATH") {
            result = result.replace("$PATH", &path);
            result = result.replace("${PATH}", &path);
        }
    }

    result
}

/// Get current system for nix flake evaluation
fn get_current_system() -> Result<String> {
    // Try to determine the current system
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        Ok("aarch64-darwin".to_string())
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        Ok("x86_64-darwin".to_string())
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        Ok("aarch64-linux".to_string())
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        Ok("x86_64-linux".to_string())
    }

    // Fallback: ask nix (only reached on unsupported platforms)
    #[cfg(not(any(
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "linux", target_arch = "x86_64")
    )))]
    {
        let output = nix_paths::cmd("nix")
            .arg("eval")
            .arg("--raw")
            .arg("--impure")
            .arg("--expr")
            .arg("builtins.currentSystem")
            .output()
            .context("Failed to determine current system")?;

        if output.status.success() {
            Ok(String::from_utf8(output.stdout)?.trim().to_string())
        } else {
            Err(anyhow!("Failed to determine current system"))
        }
    }
}

/// Get attribute name for mode
fn get_attr_name(mode: &Mode) -> &'static str {
    match mode {
        Mode::Pure => "pure",
        Mode::Default | Mode::Auto => "default",
    }
}

/// Ensure DX_ALLOWED_PATHS is set from current PATH
fn ensure_dx_allowed_paths() -> Result<()> {
    if let Ok(current_path) = env::var("PATH") {
        // Filter out system paths, keep only nix store and dx paths
        let allowed_paths: Vec<&str> = current_path
            .split(':')
            .filter(|p| {
                // Keep nix store paths and dx paths, exclude system paths
                p.starts_with("/nix/store/")
                    || p.contains(".dx")
                    || (!p.starts_with("/usr/")
                        && !p.starts_with("/sbin")
                        && !p.starts_with("/bin"))
            })
            .collect();

        if !allowed_paths.is_empty() {
            let dx_allowed = allowed_paths.join(":");
            env::set_var("DX_ALLOWED_PATHS", &dx_allowed);
            debug_log(&format!("Set DX_ALLOWED_PATHS: {}", dx_allowed));
        }
    }
    Ok(())
}

/// Save devshell state to file
fn save_devshell_state(path: &Path, source: &CandidateSource, mode: &Mode) -> Result<()> {
    use crate::xdg_paths::DxPaths;

    let dx_paths = DxPaths::new().map_err(|e| anyhow!("Failed to get DX paths: {}", e))?;
    let state_file = dx_paths.state_root.join("devshell_state.json");

    // Create directory if needed
    if let Some(parent) = state_file.parent() {
        fs::create_dir_all(parent)?;
    }

    // Create state with current environment hash
    let env_hash = compute_env_hash();
    let state = State {
        in_devshell: true,
        source: Some(source.clone()),
        root_path: Some(path.to_path_buf()),
        mode: Some(mode.clone()),
        env_hash: Some(env_hash),
    };

    let content = serde_json::to_string_pretty(&state)?;
    fs::write(&state_file, content)?;

    Ok(())
}

/// Compute a hash of relevant environment variables
fn compute_env_hash() -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();

    // Hash key environment variables that indicate devshell state
    let env_vars = ["PATH", "DX_ALLOWED_PATHS", "NIX_PATH", "IN_NIX_SHELL"];
    for var in &env_vars {
        if let Ok(value) = env::var(var) {
            var.hash(&mut hasher);
            value.hash(&mut hasher);
        }
    }

    format!("{:x}", hasher.finish())
}

/// Debug logging helper
fn debug_log(message: &str) {
    if env::var("DX_DEBUG").map(|v| v == "1").unwrap_or(false) {
        eprintln!("dx devshell: {}", message);
    }
}

/// Initialize devshell in the specified directory
pub fn init_devshell(
    path: &Path,
    pure: bool,
    default: bool,
    guided: bool,
    track: bool,
    exclude: bool,
    dry_run: bool,
) -> Result<()> {
    if dry_run {
        return init_devshell_dry_run(path, pure, default, guided, track, exclude);
    }

    // Determine mode based on flags
    let mode = if pure {
        Mode::Pure
    } else if default {
        Mode::Default
    } else if guided {
        // Interactive mode selection
        return init_devshell_guided(path, track, exclude);
    } else {
        // Default to pure mode if no explicit choice
        Mode::Pure
    };

    // Check if we're in a git repository
    let in_git_repo = find_git_root(path).is_some();
    let track_files = track || (!exclude && !in_git_repo);

    // Create flake.nix if it doesn't exist
    let flake_path = path.join("flake.nix");
    if !flake_path.exists() {
        let flake_content = generate_flake_nix(&mode)?;
        fs::write(&flake_path, flake_content)
            .with_context(|| format!("Failed to write {}", flake_path.display()))?;
        println!("Created flake.nix");
    } else {
        println!("flake.nix already exists, skipping");
    }

    // Create .envrc
    let envrc_path = path.join(".envrc");
    if !envrc_path.exists() {
        let envrc_content = generate_envrc(&mode)?;
        fs::write(&envrc_path, envrc_content)
            .with_context(|| format!("Failed to write {}", envrc_path.display()))?;
        println!("Created .envrc");
    } else {
        println!(".envrc already exists, skipping");
    }

    // Create .envrc.mode file to persist the mode choice
    let mode_path = path.join(".envrc.mode");
    fs::write(&mode_path, mode.to_string())
        .with_context(|| format!("Failed to write {}", mode_path.display()))?;
    println!("Created .envrc.mode ({})", mode);

    // Handle git tracking/exclusion
    if in_git_repo {
        handle_git_tracking(path, track_files)?;
    }

    // Create .dx-devshell.info with metadata
    let info_path = path.join(".dx-devshell.info");
    let info_content = generate_info_file(&mode, track_files, in_git_repo)?;
    fs::write(&info_path, info_content)
        .with_context(|| format!("Failed to write {}", info_path.display()))?;

    if in_git_repo && !track_files {
        println!(
            "✅ Devshell initialized with {} mode (files excluded from git)",
            mode
        );
    } else {
        println!("✅ Devshell initialized with {} mode", mode);
    }

    println!();
    println!("Next steps:");
    println!("  1. Run 'direnv allow' to enable the devshell");
    println!("  2. Customize flake.nix with your project dependencies");
    println!("  3. Run 'dx devshell activate' or change to this directory");

    Ok(())
}

/// Dry run mode - show what would be created
fn init_devshell_dry_run(
    path: &Path,
    pure: bool,
    default: bool,
    guided: bool,
    track: bool,
    exclude: bool,
) -> Result<()> {
    let mode = if pure {
        Mode::Pure
    } else if default {
        Mode::Default
    } else {
        Mode::Pure
    };

    let in_git_repo = find_git_root(path).is_some();
    let track_files = track || (!exclude && !in_git_repo);

    println!("DRY RUN - Would create the following files:");
    println!();

    // Check existing files
    let flake_exists = path.join("flake.nix").exists();
    let envrc_exists = path.join(".envrc").exists();

    if !flake_exists {
        println!("📄 flake.nix (Nix flake with {} devshell)", mode);
    } else {
        println!("📄 flake.nix (exists, would skip)");
    }

    if !envrc_exists {
        println!("📄 .envrc (direnv configuration)");
    } else {
        println!("📄 .envrc (exists, would skip)");
    }

    println!("📄 .envrc.mode (mode: {})", mode);
    println!("📄 .dx-devshell.info (metadata)");

    if in_git_repo {
        if track_files {
            println!("🔍 Git: Files would be tracked in repository");
        } else {
            println!("🔍 Git: Files would be excluded (.gitignore)");
        }
    } else {
        println!("🔍 Not in git repository");
    }

    println!();
    println!("Run without --dry-run to create these files.");

    Ok(())
}

/// Guided interactive initialization
fn init_devshell_guided(path: &Path, track: bool, exclude: bool) -> Result<()> {
    use std::io::{self, Write};

    println!("🎯 Guided devshell initialization");
    println!();

    // Choose mode
    println!("Choose devshell mode:");
    println!("  1. Pure mode (isolated, reproducible)");
    println!("  2. Default mode (access to system packages)");
    print!("Enter choice [1]: ");
    io::stdout().flush()?;

    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    let choice = input.trim();

    let mode = match choice {
        "2" => Mode::Default,
        "1" | "" => Mode::Pure,
        _ => {
            println!("Invalid choice, using pure mode");
            Mode::Pure
        }
    };

    // Git tracking choice
    let in_git_repo = find_git_root(path).is_some();
    let track_files = if in_git_repo && !track && !exclude {
        println!();
        println!("This directory is in a git repository.");
        println!("Should devshell files be tracked in git?");
        println!("  y. Yes, track files (good for team development)");
        println!("  n. No, exclude files (personal environment)");
        print!("Track files [n]: ");
        io::stdout().flush()?;

        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        let choice = input.trim().to_lowercase();
        choice == "y" || choice == "yes"
    } else {
        track || (!exclude && !in_git_repo)
    };

    println!();
    println!("Configuration:");
    println!("  Mode: {}", mode);
    println!("  Track in git: {}", if track_files { "yes" } else { "no" });

    print!("\nProceed with initialization? [Y/n]: ");
    io::stdout().flush()?;

    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    let proceed = input.trim().to_lowercase();

    if proceed == "n" || proceed == "no" {
        println!("Initialization cancelled.");
        return Ok(());
    }

    // Proceed with actual initialization
    init_devshell(
        path,
        mode == Mode::Pure,
        mode == Mode::Default,
        false, // guided=false to avoid recursion
        track_files,
        !track_files,
        false, // dry_run=false
    )
}

/// Generate flake.nix content based on mode
fn generate_flake_nix(mode: &Mode) -> Result<String> {
    let template = match mode {
        Mode::Pure => include_str!("templates/flake-pure.nix"),
        Mode::Default => include_str!("templates/flake-default.nix"),
        Mode::Auto => include_str!("templates/flake-pure.nix"), // default to pure
    };

    Ok(template.to_string())
}

/// Generate .envrc content based on mode
fn generate_envrc(mode: &Mode) -> Result<String> {
    let attr = match mode {
        Mode::Pure => ".#pure",
        Mode::Default => ".#default",
        Mode::Auto => ".#default",
    };

    Ok(format!("use flake {}\n", attr))
}

/// Generate .dx-devshell.info metadata file
fn generate_info_file(mode: &Mode, tracked: bool, in_git: bool) -> Result<String> {
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let content = format!(
        r#"# dx devshell metadata (do not edit manually)
mode={}
created={}
tracked={}
git_repo={}
version=1
"#,
        mode, timestamp, tracked, in_git
    );

    Ok(content)
}

/// Handle git tracking and .gitignore
fn handle_git_tracking(path: &Path, track_files: bool) -> Result<()> {
    let gitignore_path = path.join(".gitignore");
    let devshell_patterns = vec![".envrc.mode", ".dx-devshell.info", ".dx-devshell-active"];

    if track_files {
        // Remove devshell patterns from .gitignore if present
        if gitignore_path.exists() {
            let content = fs::read_to_string(&gitignore_path)?;
            let lines: Vec<&str> = content
                .lines()
                .filter(|line| !devshell_patterns.contains(&line.trim()))
                .collect();

            if lines.len() * 2 < content.lines().count() {
                // Only rewrite if we removed something
                fs::write(&gitignore_path, lines.join("\n") + "\n")?;
                println!("Updated .gitignore (removed devshell exclusions)");
            }
        }
    } else {
        // Add devshell patterns to .gitignore
        let mut gitignore_content = if gitignore_path.exists() {
            fs::read_to_string(&gitignore_path)?
        } else {
            String::new()
        };

        let mut added_patterns = Vec::new();
        for pattern in &devshell_patterns {
            if !gitignore_content.contains(pattern) {
                if !gitignore_content.is_empty() && !gitignore_content.ends_with('\n') {
                    gitignore_content.push('\n');
                }
                gitignore_content.push_str(&format!("{}\n", pattern));
                added_patterns.push(*pattern);
            }
        }

        if !added_patterns.is_empty() {
            // Add a comment section
            if !gitignore_content.contains("# dx devshell") {
                gitignore_content = format!(
                    "{}\n# dx devshell\n{}",
                    gitignore_content.trim_end(),
                    added_patterns.join("\n")
                );
            }

            fs::write(&gitignore_path, gitignore_content)?;
            println!("Updated .gitignore (excluded devshell files)");
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_mode_parsing() {
        assert_eq!("auto".parse::<Mode>().unwrap(), Mode::Auto);
        assert_eq!("pure".parse::<Mode>().unwrap(), Mode::Pure);
        assert_eq!("default".parse::<Mode>().unwrap(), Mode::Default);
        assert_eq!("impure".parse::<Mode>().unwrap(), Mode::Default);
        assert!("invalid".parse::<Mode>().is_err());
    }

    #[test]
    fn test_candidate_detection() {
        let temp_dir = TempDir::new().unwrap();
        let config = DevshellConfig::default();

        // No candidates initially
        let candidates = search_candidates(temp_dir.path(), &config).unwrap();
        assert!(candidates.is_empty());

        // Create .envrc
        std::fs::write(temp_dir.path().join(".envrc"), "use flake").unwrap();
        let candidates = search_candidates(temp_dir.path(), &config).unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].source, CandidateSource::Envrc);
    }

    #[test]
    fn test_optout_behavior() {
        let temp_dir = TempDir::new().unwrap();
        let config = DevshellConfig::default();

        // Create .envrc and optout marker
        std::fs::write(temp_dir.path().join(".envrc"), "use flake").unwrap();
        std::fs::write(temp_dir.path().join(".dx-devshell.ignore"), "").unwrap();

        let candidates = search_candidates(temp_dir.path(), &config).unwrap();
        assert!(candidates.is_empty());
    }

    /// Activate a made-up project with a stand-in `direnv` whose status gives `allowed`.
    /// Returns the result and the calls `direnv` got.
    fn activate_with_stand_in(allowed: &str) -> (Result<()>, String) {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new().unwrap();
        let project = dir.path().join("project");
        fs::create_dir(&project).unwrap();
        fs::write(project.join(".envrc"), "use flake\n").unwrap();
        let calls = dir.path().join("calls");
        let direnv = dir.path().join("direnv");
        fs::write(
            &direnv,
            format!(
                "#!/bin/sh\necho \"$*\" >> '{}'\n\
                 if [ \"$1\" = status ]; then echo 'Found RC allowed {allowed}'; fi\n",
                calls.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&direnv, fs::Permissions::from_mode(0o755)).unwrap();

        let names = ["PATH", "XDG_STATE_HOME", "DX_DEV_SHELL_ACTIVE"];
        let before = names.map(|name| (name, env::var_os(name)));
        let path = env::var("PATH").unwrap();
        env::set_var("PATH", format!("{}:{path}", dir.path().display()));
        env::set_var("XDG_STATE_HOME", dir.path().join("state"));

        let result = activate_with_direnv(&project, &Mode::Auto);

        for (name, value) in before {
            match value {
                Some(value) => env::set_var(name, value),
                None => env::remove_var(name),
            }
        }
        (result, fs::read_to_string(calls).unwrap())
    }

    // direnv says true or false up to 2.32, and 0 (allowed), 1 (not yet) or 2 (denied) since.
    #[test]
    fn an_envrc_that_is_not_allowed_is_left_to_the_user() {
        for allowed in ["false", "1", "2"] {
            let (result, calls) = activate_with_stand_in(allowed);

            let error = result.expect_err(allowed).to_string();
            assert!(error.contains("direnv allow"), "{allowed}: {error}");
            assert_eq!(calls, "status\n", "{allowed}");
        }
    }

    #[test]
    fn an_allowed_envrc_is_activated() {
        for allowed in ["true", "0"] {
            let (result, calls) = activate_with_stand_in(allowed);

            assert!(result.is_ok(), "{allowed}: {result:?}");
            assert_eq!(calls, "status\nexport zsh\n", "{allowed}");
        }
    }

    #[test]
    fn test_generate_envrc() {
        assert_eq!(generate_envrc(&Mode::Pure).unwrap(), "use flake .#pure\n");
        assert_eq!(
            generate_envrc(&Mode::Default).unwrap(),
            "use flake .#default\n"
        );
        assert_eq!(
            generate_envrc(&Mode::Auto).unwrap(),
            "use flake .#default\n"
        );
    }
}
