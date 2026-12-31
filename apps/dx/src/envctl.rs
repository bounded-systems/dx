use crate::xdg_paths::DxPaths;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Deserialize, Serialize)]
pub struct StartupCfg {
    pub restrict_by_default: bool,
    pub baseline: Vec<String>,
    pub allowlist_dirs: Vec<String>,
    pub allowlist_bins: Vec<String>,
}

impl Default for StartupCfg {
    fn default() -> Self {
        StartupCfg {
            restrict_by_default: true,
            baseline: vec![
                "~/.dx/bin".to_string(),
                "/usr/bin".to_string(),
                "/bin".to_string(),
                "/sbin".to_string(),
            ],
            allowlist_dirs: vec![],
            allowlist_bins: vec![],
        }
    }
}

/// Detect if we're running inside a development shell
pub fn detect_devshell() -> bool {
    env::var("IN_NIX_SHELL").is_ok()
        || env::var("NIX_DEVSHELL").is_ok()
        || env::var("DEVSHELL").is_ok()
        || env::var("DEVENV_DIR").is_ok()
        || env::var("DX_IN_DEV").is_ok()
}

/// Load startup configuration from startup.toml, with sensible defaults
pub fn load_cfg(dx_paths: &DxPaths) -> StartupCfg {
    let config_path = dx_paths.startup_toml();

    if let Ok(content) = fs::read_to_string(&config_path) {
        match toml::from_str(&content) {
            Ok(cfg) => cfg,
            Err(e) => {
                eprintln!(
                    "Warning: failed to parse {}: {}. Using defaults.",
                    config_path.display(),
                    e
                );
                default_cfg(dx_paths)
            }
        }
    } else {
        default_cfg(dx_paths)
    }
}

/// Create default startup configuration
fn default_cfg(dx_paths: &DxPaths) -> StartupCfg {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"));
    let dx_bin = dx_paths
        .bin_root()
        .display()
        .to_string()
        .replace(&home.display().to_string(), "~");

    StartupCfg {
        restrict_by_default: true,
        baseline: vec![
            dx_bin,
            "/usr/bin".to_string(),
            "/bin".to_string(),
            "/sbin".to_string(),
        ],
        allowlist_dirs: vec![],
        allowlist_bins: vec![],
    }
}

/// Save startup configuration to startup.toml
pub fn save_cfg(cfg: &StartupCfg, dx_paths: &DxPaths) -> Result<()> {
    let config_path = dx_paths.startup_toml();
    let content =
        toml::to_string_pretty(cfg).context("Failed to serialize startup configuration")?;

    fs::write(&config_path, content)
        .with_context(|| format!("Failed to write {}", config_path.display()))?;

    Ok(())
}

/// Ensure dx shim exists in ~/.config/dx/bin/
pub fn ensure_bin_shim(dx_paths: &DxPaths) -> Result<PathBuf> {
    let bin_dir = dx_paths.bin_root();
    fs::create_dir_all(&bin_dir)
        .with_context(|| format!("Failed to create {}", bin_dir.display()))?;

    let dx_path = which::which("dx").context("dx not found in PATH - cannot create shim")?;

    let shim_path = bin_dir.join("dx");

    // Remove existing shim if present
    if shim_path.exists() {
        fs::remove_file(&shim_path).ok();
    }

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&dx_path, &shim_path).with_context(|| {
            format!(
                "Failed to create symlink {} -> {}",
                shim_path.display(),
                dx_path.display()
            )
        })?;
    }

    #[cfg(not(unix))]
    {
        let wrapper_content = format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", dx_path.display());
        fs::write(&shim_path, wrapper_content).with_context(|| {
            format!("Failed to write wrapper script to {}", shim_path.display())
        })?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&shim_path, fs::Permissions::from_mode(0o755))?;
        }
    }

    Ok(shim_path)
}

/// Generate shell hook code for startup restriction
pub fn render_hook(shell: &str, cfg: &StartupCfg, _dx_paths: &DxPaths) -> String {
    if !cfg.restrict_by_default {
        return "# dx env restriction disabled\n".to_string();
    }

    // Build PATH from baseline; expand ~ to home directory
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    let expand_path = |s: &str| s.replace("~", &home.display().to_string());

    let mut path_parts: Vec<String> = cfg.baseline.iter().map(|s| expand_path(s)).collect();
    path_parts.extend(cfg.allowlist_dirs.iter().map(|s| expand_path(s)));

    let path_expr = path_parts.join(":");

    match shell {
        "zsh" | "bash" => format!(
            r#"# >>> dx env ({shell}) >>>
if [[ $- == *i* ]]; then
  if [[ -z "$IN_NIX_SHELL" && -z "$NIX_DEVSHELL" && -z "$DEVSHELL" && -z "$DX_IN_DEV" && -z "$DX_ENV_DISABLE" ]]; then
    export PATH="{path}"
    export DX_SHELL_GATED=1
  fi
fi
# <<< dx env <<<
"#,
            shell = shell,
            path = path_expr
        ),
        "fish" => {
            let path_list: Vec<String> = path_parts.iter().map(|p| format!("\"{}\"", p)).collect();
            format!(
                r#"# >>> dx env (fish) >>>
if status is-interactive
  if test -z "$IN_NIX_SHELL" -a -z "$NIX_DEVSHELL" -a -z "$DEVSHELL" -a -z "$DX_IN_DEV" -a -z "$DX_ENV_DISABLE"
    set -gx PATH {path_list}
    set -gx DX_SHELL_GATED 1
  end
end
# <<< dx env <<<
"#,
                path_list = path_list.join(" ")
            )
        }
        _ => format!(
            "# dx: unsupported shell '{}' - use zsh, bash, or fish\n",
            shell
        ),
    }
}

/// Get shell RC file path for integration
pub fn get_shell_rc_path(shell: &str) -> Option<PathBuf> {
    let home = dirs::home_dir()?;

    match shell {
        "zsh" => Some(home.join(".zshrc")),
        "bash" => {
            // Prefer .bash_profile on macOS, .bashrc on Linux
            let bash_profile = home.join(".bash_profile");
            let bashrc = home.join(".bashrc");

            if cfg!(target_os = "macos") && bash_profile.exists() {
                Some(bash_profile)
            } else {
                Some(bashrc)
            }
        }
        "fish" => Some(home.join(".config/fish/config.fish")),
        _ => None,
    }
}

/// Install or uninstall shell integration hook
pub fn manage_shell_integration(
    shell: &str,
    cfg: &StartupCfg,
    dx_paths: &DxPaths,
    uninstall: bool,
) -> Result<()> {
    let rc_path =
        get_shell_rc_path(shell).ok_or_else(|| anyhow::anyhow!("Unsupported shell: {}", shell))?;

    let start_marker = format!("# >>> dx env ({}) >>>", shell);
    let end_marker = "# <<< dx env <<<";

    // Read existing RC file content
    let content = fs::read_to_string(&rc_path).unwrap_or_default();
    let lines: Vec<&str> = content.lines().collect();

    // Find existing hook block
    let mut start_idx = None;
    let mut end_idx = None;

    for (i, line) in lines.iter().enumerate() {
        if line.starts_with(&start_marker) {
            start_idx = Some(i);
        } else if line.starts_with(end_marker) && start_idx.is_some() {
            end_idx = Some(i);
            break;
        }
    }

    // Build new content - collect as owned strings to avoid borrow checker issues
    let mut new_lines: Vec<String> = Vec::new();

    if let (Some(start), Some(end)) = (start_idx, end_idx) {
        // Remove existing block
        new_lines.extend(lines[..start].iter().map(|&s| s.to_string()));
        new_lines.extend(lines[end + 1..].iter().map(|&s| s.to_string()));
    } else {
        // No existing block, keep all lines
        new_lines.extend(lines.iter().map(|&s| s.to_string()));
    }

    // Add new hook if not uninstalling
    if !uninstall {
        if !new_lines.is_empty() {
            new_lines.push("".to_string()); // Add blank line before hook
        }

        let hook_content = render_hook(shell, cfg, dx_paths);
        for line in hook_content.lines() {
            new_lines.push(line.to_string());
        }
    }

    // Write back to file
    let new_content = new_lines.join("\n") + if new_lines.is_empty() { "" } else { "\n" };

    // Create directory if needed (for fish)
    if let Some(parent) = rc_path.parent() {
        fs::create_dir_all(parent)?;
    }

    fs::write(&rc_path, new_content)
        .with_context(|| format!("Failed to write {}", rc_path.display()))?;

    let action = if uninstall { "Removed" } else { "Added" };
    eprintln!("{} dx env hook in {}", action, rc_path.display());

    Ok(())
}

/// Detect current shell from environment
pub fn detect_shell() -> String {
    env::var("SHELL")
        .unwrap_or_default()
        .split('/')
        .next_back()
        .unwrap_or("zsh")
        .to_string()
}

/// Generate chain-safe interactive shell hooks (safe with Warp)
pub fn render_interactive_hooks(shell: &str) -> String {
    match shell {
        "zsh" => r#"# >>> dx hooks >>>
# Chain-safe: use add-zsh-hook so we don't clobber Warp or other plugins
autoload -Uz add-zsh-hook

# Run before each command executes
function _dx_preexec() {
  # lightweight guardrails only; keep fast
  # examples:
  # [[ -n "$DX_SHELL_GATED" ]] && :   # no-op if gated
  return 0
}

# Run just before the prompt renders
function _dx_precmd() {
  # e.g., verify devshell detection only once per prompt
  # : # keep minimal to avoid jitter
  return 0
}

# Register once
add-zsh-hook -U preexec _dx_preexec
add-zsh-hook -U precmd  _dx_precmd
# <<< dx hooks <<<
"#
        .to_string(),
        "bash" => r#"# >>> dx hooks >>>
# Preserve any existing PROMPT_COMMAND
__dx_orig_pc="${PROMPT_COMMAND:-}"

__dx_precmd() {
  # minimal prompt-time logic
  return 0
}

# Chain (prepend) without losing the original
if [[ -n "$__dx_orig_pc" ]]; then
  PROMPT_COMMAND="__dx_precmd; $__dx_orig_pc"
else
  PROMPT_COMMAND="__dx_precmd"
fi

# Approximate preexec with DEBUG trap (don't spam; keep tiny)
__dx_preexec() {
  # $BASH_COMMAND is the command about to run
  return 0
}
# Chain our DEBUG trap if none; if one exists, bash concatenates handlers
trap '__dx_preexec' DEBUG
# <<< dx hooks <<<
"#
        .to_string(),
        "fish" => r#"# >>> dx hooks >>>
if functions -q --on-event fish_preexec
  functions -e __dx_preexec 2>/dev/null
  function __dx_preexec --on-event fish_preexec
    # lightweight only
  end
end

if functions -q --on-event fish_prompt
  # post-prompt analog:
  functions -e __dx_precmd 2>/dev/null
  function __dx_precmd --on-event fish_postexec
    # minimal work
  end
end
# <<< dx hooks <<<
"#
        .to_string(),
        _ => format!(
            "# dx: unsupported shell '{}' for interactive hooks\n",
            shell
        ),
    }
}

/// Get appropriate shell RC file path for interactive hooks
pub fn get_interactive_rc_path(shell: &str) -> Option<PathBuf> {
    let home = dirs::home_dir()?;

    match shell {
        "zsh" => Some(home.join(".zshrc")),
        "bash" => Some(home.join(".bashrc")),
        "fish" => Some(home.join(".config/fish/config.fish")),
        _ => None,
    }
}

/// Manage interactive shell hooks (enable/disable)
pub fn manage_interactive_hooks(shell: &str, enable: bool) -> Result<()> {
    let rc_path = get_interactive_rc_path(shell)
        .ok_or_else(|| anyhow::anyhow!("Unsupported shell for interactive hooks: {}", shell))?;

    let start_marker = "# >>> dx hooks >>>";
    let end_marker = "# <<< dx hooks <<<";

    // Read existing RC file content
    let content = fs::read_to_string(&rc_path).unwrap_or_default();
    let lines: Vec<&str> = content.lines().collect();

    // Find existing hook block
    let mut start_idx = None;
    let mut end_idx = None;

    for (i, line) in lines.iter().enumerate() {
        if line.trim() == start_marker {
            start_idx = Some(i);
        } else if line.trim() == end_marker && start_idx.is_some() {
            end_idx = Some(i);
            break;
        }
    }

    // Build new content
    let mut new_lines: Vec<String> = Vec::new();

    if let (Some(start), Some(end)) = (start_idx, end_idx) {
        // Remove existing block
        new_lines.extend(lines[..start].iter().map(|&s| s.to_string()));
        new_lines.extend(lines[end + 1..].iter().map(|&s| s.to_string()));
    } else {
        // No existing block, keep all lines
        new_lines.extend(lines.iter().map(|&s| s.to_string()));
    }

    // Add new hooks if enabling
    if enable {
        if !new_lines.is_empty() {
            new_lines.push("".to_string()); // Add blank line before hooks
        }

        let hook_content = render_interactive_hooks(shell);
        for line in hook_content.lines() {
            new_lines.push(line.to_string());
        }
    }

    // Write back to file
    let new_content = new_lines.join("\n") + if new_lines.is_empty() { "" } else { "\n" };

    // Create directory if needed (for fish)
    if let Some(parent) = rc_path.parent() {
        fs::create_dir_all(parent)?;
    }

    // Create backup before first modification
    let backup_path = PathBuf::from(format!("{}.dx.bak", rc_path.display()));
    if !backup_path.exists() && rc_path.exists() {
        fs::copy(&rc_path, &backup_path)
            .with_context(|| format!("Failed to create backup {}", backup_path.display()))?;
    }

    fs::write(&rc_path, new_content)
        .with_context(|| format!("Failed to write {}", rc_path.display()))?;

    let action = if enable { "Enabled" } else { "Disabled" };
    eprintln!("{} dx interactive hooks in {}", action, rc_path.display());

    Ok(())
}

/// Check if interactive hooks are enabled for a shell
pub fn interactive_hooks_status(shell: &str) -> bool {
    if let Some(rc_path) = get_interactive_rc_path(shell) {
        if let Ok(content) = fs::read_to_string(&rc_path) {
            return content.contains("# >>> dx hooks >>>");
        }
    }
    false
}

/// Returns a POSIX-safe printf snippet that emits Warp's auto hook.
/// This is a runtime hook that does NOT write to dotfiles - used by dx run shell --warpify.
/// `shell` is "bash" | "zsh" | "fish" (default "bash"), `uname` like "Darwin"/"Linux".
pub fn render_warp_auto_hook_for(shell: &str, uname: &str) -> String {
    // DCS: ESC P ... ST: 0x1b 'P' ... 0x9c
    // We use printf with interpolated shell/uname values.
    // Example emitted payload:
    //   \eP$f{"hook":"SourcedRcFileForWarp","value":{"shell":"zsh","uname":"Darwin"}}\x9c
    format!(
        "printf '\\eP$f{{\"hook\":\"SourcedRcFileForWarp\",\"value\":{{\"shell\":\"{}\",\"uname\":\"{}\"}}}}\\x9c'",
        shell, uname
    )
}

/// Render Warp auto-warpify integration (optional)
pub fn render_warp_integration(shell: &str, enable: bool) -> String {
    if !enable {
        return String::new();
    }

    match shell {
        "zsh" => r#"# Warp auto-warpify integration (optional)
if [[ "$TERM_PROGRAM" == "WarpTerminal" ]] && [[ -z "$WARP_IS_SUBSHELL" ]]; then
  printf '\eP$f{"hook": "SourcedRcFileForWarp", "value": { "shell": "zsh"}}\x9c'
fi
"#
        .to_string(),
        "bash" => r#"# Warp auto-warpify integration (optional)
if [[ "$TERM_PROGRAM" == "WarpTerminal" ]] && [[ -z "$WARP_IS_SUBSHELL" ]]; then
  printf '\eP$f{"hook": "SourcedRcFileForWarp", "value": { "shell": "bash"}}\x9c'
fi
"#
        .to_string(),
        "fish" => r#"# Warp auto-warpify integration (optional)
if test "$TERM_PROGRAM" = "WarpTerminal"; and test -z "$WARP_IS_SUBSHELL"
  printf '\eP$f{"hook": "SourcedRcFileForWarp", "value": { "shell": "fish"}}\x9c'
end
"#
        .to_string(),
        _ => String::new(),
    }
}

/// Takeover shell configuration (replaces HM symlinks with dx-managed files)
pub fn takeover_shell_config(
    shell: &str,
    cfg: &StartupCfg,
    dx_paths: &DxPaths,
    migrate_hm_vars: bool,
    migrate_path: bool,
    migrate_plugins: bool,
    uninstall: bool,
) -> Result<()> {
    let home =
        dirs::home_dir().ok_or_else(|| anyhow::anyhow!("Cannot determine home directory"))?;

    if uninstall {
        return restore_shell_config(shell);
    }

    match shell {
        "zsh" => takeover_zsh_config(
            &home,
            cfg,
            dx_paths,
            migrate_hm_vars,
            migrate_path,
            migrate_plugins,
        ),
        "bash" => takeover_bash_config(
            &home,
            cfg,
            dx_paths,
            migrate_hm_vars,
            migrate_path,
            migrate_plugins,
        ),
        "fish" => takeover_fish_config(
            &home,
            cfg,
            dx_paths,
            migrate_hm_vars,
            migrate_path,
            migrate_plugins,
        ),
        _ => Err(anyhow::anyhow!("Unsupported shell for takeover: {}", shell)),
    }
}

/// Takeover zsh configuration
fn takeover_zsh_config(
    home: &Path,
    cfg: &StartupCfg,
    dx_paths: &DxPaths,
    migrate_hm_vars: bool,
    migrate_path: bool,
    migrate_plugins: bool,
) -> Result<()> {
    let zshenv = home.join(".zshenv");
    let zshrc = home.join(".zshrc");

    // Backup existing files if they're not already backed up
    backup_if_needed(&zshenv)?;
    backup_if_needed(&zshrc)?;

    // Create minimal .zshenv with dx hook (primary PATH control)
    let zshenv_content = r#"# >>> dx env (managed) >>>
# Generated by `dx env init --takeover`
if [ -z "${DX_ENV_HOOKED:-}" ] && [ -x "$HOME/.config/dx/bin/dx" ]; then
  export DX_ENV_HOOKED=1
  eval "$("$HOME/.config/dx/bin/dx" env hook --shell zsh)"
fi
# <<< dx env <<<
"#;

    fs::write(&zshenv, zshenv_content)
        .with_context(|| format!("Failed to write {}", zshenv.display()))?;

    // Create .zshrc with minimal content (only for devshells if migrate_plugins)
    let mut zshrc_content = String::from("# >>> dx env (managed) >>>\n");

    if migrate_plugins {
        zshrc_content.push_str(
            r#"
# Load extras only when devshell is active
if [[ -n "$DX_IN_DEV" || -n "$IN_NIX_SHELL" || -n "$NIX_DEVSHELL" ]]; then
  # Completions
  autoload -U compinit && compinit
  
  # Development tools (available in devshell)
  # eval "$(zoxide init zsh)" 2>/dev/null || true
  # eval "$(starship init zsh)" 2>/dev/null || true
  # eval "$(direnv hook zsh)" 2>/dev/null || true
fi

"#,
        );
    }

    // Basic history setup (safe everywhere)
    zshrc_content.push_str(
        r#"
# History (safe anywhere)
HISTSIZE=10000
SAVEHIST=10000
HISTFILE="$HOME/.zsh_history"
mkdir -p "$(dirname "$HISTFILE")"
setopt HIST_FCNTL_LOCK HIST_IGNORE_DUPS HIST_IGNORE_SPACE SHARE_HISTORY
unsetopt APPEND_HISTORY EXTENDED_HISTORY
"#,
    );

    zshrc_content.push_str("# <<< dx env <<<\n");

    fs::write(&zshrc, zshrc_content)
        .with_context(|| format!("Failed to write {}", zshrc.display()))?;

    eprintln!(
        "dx: Takeover complete - replaced {} and {}",
        zshenv.display(),
        zshrc.display()
    );
    Ok(())
}

/// Takeover bash configuration  
fn takeover_bash_config(
    home: &Path,
    cfg: &StartupCfg,
    dx_paths: &DxPaths,
    migrate_hm_vars: bool,
    migrate_path: bool,
    migrate_plugins: bool,
) -> Result<()> {
    let bashrc = home.join(".bashrc");
    let bash_profile = home.join(".bash_profile");
    let profile = home.join(".profile");

    // Backup existing files
    backup_if_needed(&bashrc)?;
    backup_if_needed(&bash_profile)?;
    backup_if_needed(&profile)?;

    // Create .bashrc with dx hook
    let bashrc_content = r#"# >>> dx env (managed) >>>
if [ -z "${DX_ENV_HOOKED:-}" ] && [ -x "$HOME/.config/dx/bin/dx" ]; then
  export DX_ENV_HOOKED=1
  eval "$("$HOME/.config/dx/bin/dx" env hook --shell bash)"
fi
# <<< dx env <<<
"#;

    fs::write(&bashrc, bashrc_content)
        .with_context(|| format!("Failed to write {}", bashrc.display()))?;

    // Create .bash_profile that sources .bashrc
    let bash_profile_content = r#"# >>> dx env (managed) >>>
if [ -f "$HOME/.bashrc" ]; then
  . "$HOME/.bashrc"
fi
# <<< dx env <<<
"#;

    fs::write(&bash_profile, bash_profile_content)
        .with_context(|| format!("Failed to write {}", bash_profile.display()))?;

    // Create .profile fallback
    let profile_content = r#"# >>> dx env (managed) >>>
[ -f "$HOME/.bashrc" ] && . "$HOME/.bashrc"
# <<< dx env <<<
"#;

    fs::write(&profile, profile_content)
        .with_context(|| format!("Failed to write {}", profile.display()))?;

    eprintln!(
        "dx: Takeover complete - replaced {}, {}, {}",
        bashrc.display(),
        bash_profile.display(),
        profile.display()
    );
    Ok(())
}

/// Takeover fish configuration
fn takeover_fish_config(
    home: &Path,
    cfg: &StartupCfg,
    dx_paths: &DxPaths,
    migrate_hm_vars: bool,
    migrate_path: bool,
    migrate_plugins: bool,
) -> Result<()> {
    let config_fish = home.join(".config/fish/config.fish");

    // Create directory if needed
    if let Some(parent) = config_fish.parent() {
        fs::create_dir_all(parent)?;
    }

    backup_if_needed(&config_fish)?;

    let config_content = r#"# >>> dx env (managed) >>>
status is-interactive; and test -x "$HOME/.config/dx/bin/dx"; and set -gx DX_ENV_HOOKED 1; and eval ( "$HOME/.config/dx/bin/dx" env hook --shell fish )
# <<< dx env <<<
"#;

    fs::write(&config_fish, config_content)
        .with_context(|| format!("Failed to write {}", config_fish.display()))?;

    eprintln!("dx: Takeover complete - replaced {}", config_fish.display());
    Ok(())
}

/// Backup file if it exists and backup doesn't already exist
fn backup_if_needed(file_path: &PathBuf) -> Result<()> {
    if file_path.exists() {
        let backup_path = PathBuf::from(format!("{}.dx.bak", file_path.display()));
        if !backup_path.exists() {
            fs::copy(file_path, &backup_path).with_context(|| {
                format!(
                    "Failed to backup {} to {}",
                    file_path.display(),
                    backup_path.display()
                )
            })?;
            eprintln!("dx: Created backup {}", backup_path.display());
        }
    }
    Ok(())
}

/// Restore shell configuration from backups
fn restore_shell_config(shell: &str) -> Result<()> {
    let home =
        dirs::home_dir().ok_or_else(|| anyhow::anyhow!("Cannot determine home directory"))?;
    let mut restored = Vec::new();

    let files_to_restore = match shell {
        "zsh" => vec![".zshenv", ".zshrc"],
        "bash" => vec![".bashrc", ".bash_profile", ".profile"],
        "fish" => vec![".config/fish/config.fish"],
        _ => return Err(anyhow::anyhow!("Unsupported shell for restore: {}", shell)),
    };

    for file in files_to_restore {
        let original = home.join(file);
        let backup = PathBuf::from(format!("{}.dx.bak", original.display()));

        if backup.exists() {
            fs::copy(&backup, &original).with_context(|| {
                format!(
                    "Failed to restore {} from {}",
                    original.display(),
                    backup.display()
                )
            })?;
            fs::remove_file(&backup)
                .with_context(|| format!("Failed to remove backup {}", backup.display()))?;
            restored.push(original.display().to_string());
        }
    }

    if !restored.is_empty() {
        eprintln!("dx: Restored: {}", restored.join(", "));
    } else {
        eprintln!("dx: No backups found to restore");
    }

    Ok(())
}

/// Generate .envrc template with lock pinning
pub fn render_envrc_template(mode: &str) -> String {
    format!(
        r#"export DIRENV_LOG_FORMAT=
watch_file flake.lock

# Allow local overrides without committing them
if [ -f .envrc.local ]; then source .envrc.local; fi

# Mode resolution: env var > file > default
MODE="${{DX_ENV_MODE:-$(cat .envrc.mode 2>/dev/null || echo {default_mode})}}"

case "$MODE" in
  pure)
    use flake ".#pure"
    export DX_ENV_MODE=pure
    ;;
  impure|default)
    use flake ".#default"
    export DX_ENV_MODE=impure
    ;;
  *)
    use flake ".#default"
    export DX_ENV_MODE=impure
    ;;
esac

# Optionally expose project-local helpers *only* inside devshell:
# PATH_add .dev/bin
"#,
        default_mode = mode
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_warp_auto_hook_for_contains_required_tokens() {
        let hook = render_warp_auto_hook_for("zsh", "Darwin");

        // Should contain the SourcedRcFileForWarp hook
        assert!(hook.contains("SourcedRcFileForWarp"));

        // Should contain DCS delimiters
        assert!(hook.contains("\\eP$f"));
        assert!(hook.contains("\\x9c"));

        // Should contain the specific shell and uname
        assert!(hook.contains("zsh"));
        assert!(hook.contains("Darwin"));

        // Should be a printf statement
        assert!(hook.starts_with("printf"));
    }

    #[test]
    fn test_render_warp_auto_hook_for_different_shells() {
        let bash_hook = render_warp_auto_hook_for("bash", "Linux");
        let zsh_hook = render_warp_auto_hook_for("zsh", "Darwin");
        let fish_hook = render_warp_auto_hook_for("fish", "Linux");

        // All should contain the same basic structure
        for hook in &[&bash_hook, &zsh_hook, &fish_hook] {
            assert!(hook.contains("SourcedRcFileForWarp"));
            assert!(hook.contains("\\eP$f"));
            assert!(hook.contains("\\x9c"));
        }

        // Each should contain its specific shell name
        assert!(bash_hook.contains("bash"));
        assert!(zsh_hook.contains("zsh"));
        assert!(fish_hook.contains("fish"));
    }
}
